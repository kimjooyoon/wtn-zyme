use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    io::Write,
    process::{Command, Stdio},
};
use wtn_zyme::Agent;

fn seal(mut bytes: Vec<u8>) -> Vec<u8> {
    bytes.extend(Sha256::digest(&bytes));
    bytes
}

#[test]
fn learned_graph_moves_between_sessions_without_training_history() {
    let mut a = Agent::open(None).unwrap();
    let program = a.tool(&json!({"call":"learn","args":[[[2],4],[[3],9],[[4],16]]}));
    let id = &program["ref"];
    let q = a.tool(&json!({"q":"image"}));
    let mut template = q["data"][0]["example"].clone();
    assert_eq!(template["ref"], *id);
    template["take"] = json!(0);
    let store = a.tool(&template);
    assert!(store["data"].is_null());
    let again = a.tool(&json!({"call":"restore","args":{"get":store["ref"]}}));
    assert_eq!(again["data"][0]["examples"], 0);
    let artifact = a.program_image(1).unwrap();
    assert_eq!(
        artifact,
        a.program_image(again["ref"].as_u64().unwrap() as u32)
            .unwrap()
    );
    let graph = a.tool(&json!({"call":"graph","ref":id}));
    let chunks = a.tool(&json!({"get":store["ref"]}));
    let mut b = Agent::certified().unwrap();
    assert_eq!(b.program_image(1), Err((36, 0)));
    let loaded = b.tool(&json!({"call":"restore","args":chunks["data"]}));
    assert_eq!(loaded["ref"], 1);
    assert_eq!(b.program_image(1).unwrap(), artifact);
    assert_eq!(
        b.tool(&json!({"call":"graph","ref":1}))["data"],
        graph["data"]
    );
    assert_eq!(
        b.tool(&json!({"call":"prove","ref":1}))["data"][0]["dag_eq_wasm"],
        true
    );
    assert_eq!(
        b.tool(&json!({"call":"run","ref":1,"args":[[17]]}))["data"],
        json!([[289]])
    );
    assert_eq!(b.request(&json!([25])).unwrap(), json!([25, 16]));
    for _ in 0..8 {
        b.tool(&json!({"take":0,"remaining":512}));
    }
    assert_eq!(b.program_image(1), Err((36, 0)));
}

#[test]
fn exact_shape_and_types_are_mandatory_even_after_resealing() {
    let mut a = Agent::open(None).unwrap();
    let data = seal(vec![53, 1, 0, 3, 0, 10, 0, 129, 32, 0, 1]);
    for i in 0..data.len() {
        let mut changed = data.clone();
        changed[i] ^= 1;
        assert!(a.load_program(&changed).is_err());
        assert!(a.load_program(&data[..i]).is_err());
    }
    for v in [
        vec![53, 1, 0, 3, 0, 10, 0, 129, 32, 0, 2],
        vec![53, 1, 0, 3, 0, 10, 0, 129, 32, 0, 0],
        vec![53, 1, 0, 3, 0, 10, 0, 10, 0, 32, 0, 1],
        vec![53, 1, 0, 3, 0, 10, 0, 129, 40, 0, 1],
        vec![53, 1, 0, 3, 0, 10, 0, 129, 41, 0, 1],
        vec![53, 1, 9, 1, 0, 10, 0],
        vec![53, 1, 0, 1, 0, 16, 0],
        vec![53, 1, 0, 1, 0, 64],
        vec![53, 1, 0, 1, 0, 128, 128],
        vec![53, 1, 0, 1, 0, 1, 1, 0, 0, 0, 0, 0, 0, 0],
        vec![53, 1, 0, 1, 0, 1, 0],
        vec![53, 1, 0, 0, 0],
    ] {
        assert!(a.load_program(&seal(v)).is_err());
    }
    assert_eq!(a.load_program(&data), Ok(1));
    assert_eq!(a.program_batch(1, &[0; 9]), Err((25, 0)));
    let mut xs = [0u8; 8].repeat(129);
    xs[65 * 8..66 * 8].fill(255);
    assert_eq!(a.program_batch(1, &xs), Err((7, 65)));
    assert_eq!(a.program_batch(1, &vec![0; 65537 * 8]), Err((4, 65537)));
}

#[test]
fn narrow_and_wide_operands_and_bit_output() {
    let mut a = Agent::open(None).unwrap();
    for n in [255u16, 256, 257, 2048, 2049] {
        let mut frame = vec![53, 1, 9];
        frame.extend(n.to_le_bytes());
        frame.extend([10, 0, 1]);
        frame.extend(u64::MAX.to_le_bytes());
        for i in 2..n {
            frame.push(if i == n - 1 { 40 } else { 36 });
            let x = if i == 2 { 0 } else { i - 1 };
            if n <= 256 {
                frame.extend([x as u8, 1]);
            } else {
                frame.extend(x.to_le_bytes());
                frame.extend(1u16.to_le_bytes());
            }
        }
        let sealed = seal(frame);
        let result = a.load_program(&sealed);
        if n > 2048 {
            assert!(result.is_err());
            continue;
        }
        let id = result.unwrap();
        assert_eq!(a.program_image(id).unwrap(), sealed);
        let xs: Vec<_> = (0..129)
            .flat_map(|i| if i == 64 { u64::MAX } else { 0 }.to_le_bytes())
            .collect();
        let mut expected = vec![0u8; 129 * 8];
        expected[64 * 8] = 1;
        assert_eq!(a.program_batch(id, &xs).unwrap(), expected);
    }
}

fn wire(frames: &[Vec<u8>]) -> Vec<Vec<u8>> {
    let mut proc = Command::new(env!("CARGO_BIN_EXE_wtn-zyme"))
        .env("PATH", "")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut input = proc.stdin.take().unwrap();
    for request in frames {
        input
            .write_all(&(request.len() as u32).to_le_bytes())
            .unwrap();
        input.write_all(request).unwrap();
    }
    drop(input);
    let output = proc.wait_with_output().unwrap();
    assert!(output.status.success());
    let mut b = output.stdout.as_slice();
    let mut out = vec![];
    while !b.is_empty() {
        let n = u32::from_le_bytes(b[..4].try_into().unwrap()) as usize;
        out.push(b[4..4 + n].to_vec());
        b = &b[4 + n..];
    }
    out
}

#[test]
fn raw_frames_export_import_and_evaluate_without_external_processes() {
    let request = rmp_serde::to_vec(
        &json!([52,{"call":"compile","args":[["arg",0],["const",7],["add",0,1]],"take":0}]),
    )
    .unwrap();
    let first = wire(&[request, vec![0x92, 53, 1]]);
    assert_eq!(&first[1][..3], &[0x92, 53, 0xc6]);
    let mut input = vec![0x93, 53, 0xce, 0, 0, 0, 1, 0xc5, 0, 16];
    input.extend(4u64.to_le_bytes());
    input.extend(5u64.to_le_bytes());
    let mut bad = input.clone();
    bad.push(0);
    let second = wire(&[first[1].clone(), bad, input, vec![0x92, 53, 1]]);
    assert_eq!(second[0], [0x92, 53, 1]);
    assert_eq!(rmp_serde::from_slice::<Value>(&second[1]).unwrap()[0], -1);
    assert_eq!(&second[2][..7], &[0x92, 53, 0xc6, 0, 0, 0, 16]);
    assert_eq!(
        &second[2][7..],
        &[11u64.to_le_bytes(), 12u64.to_le_bytes()].concat()
    );
    assert_eq!(second[3], first[1]);
}

#[test]
fn focus_only_traverses_requested_edges_and_returns_copyable_restore() {
    let mut a = Agent::open(None).unwrap();
    let job = a.tool(&json!({"call":"compile","args":[["arg",0],["const",3],["mul",0,1],["add",2,2],["ge",3,0]]}));
    assert_eq!(job["ref"], 1);
    let template = a.tool(&json!({"q":"focus"}));
    let v = a.tool(&template["data"][0]["example"]);
    assert_eq!(
        v["data"],
        json!([
            [4, "ge", "bit", [3, 0]],
            [3, "add", "u64", [2, 2]],
            [0, "arg", "u64", 0]
        ])
    );
    let v = a.tool(&json!({"call":"focus","ref":1,"args":[3,1],"tokens":160}));
    assert_eq!(v["n"], 2);
    assert_eq!(
        a.tool(&json!({"call":"focus","ref":1,"args":[2,0]}))["data"],
        json!([[2, "mul", "u64", [0, 1]]])
    );
    assert!(a.tool(&json!({"call":"focus","ref":1,"args":[1,5]}))["fault"].is_string());
    let save = a.tool(&json!({"call":"image","ref":1,"take":0}));
    let next = a.tool(&json!({"q":"restore"}));
    let example = &next["data"][0]["example"];
    assert_eq!(example["args"]["get"], save["ref"]);
    let restored = a.tool(example);
    assert_eq!(
        a.tool(&json!({"call":"run","ref":restored["ref"],"args":[[5]]}))["data"],
        json!([[1]])
    );
}

#[test]
fn complete_affine_decision_and_nonlinear_witness() {
    let run = |a: Value, b: Value| {
        let frames = [
            json!([52,{"call":"compile","args":a}]),
            json!([52,{"call":"compile","args":b}]),
            json!([52,{"call":"compare","ref":1,"args":[2]}]),
        ]
        .map(|x| rmp_serde::to_vec(&x).unwrap());
        rmp_serde::from_slice::<Value>(&wire(&frames)[2]).unwrap()[1]["data"][0].clone()
    };
    let double = json!([["arg", 0], ["add", 0, 0]]);
    let twice = json!([["arg", 0], ["const", 2], ["mul", 1, 0]]);
    assert_eq!(
        run(double.clone(), twice),
        json!({"method":"two_points","equal":true,"counterexample":null})
    );
    let triple = json!([["arg", 0], ["const", 3], ["mul", 0, 1]]);
    assert_eq!(run(double.clone(), triple)["counterexample"], json!([1]));
    let shifted = json!([["arg", 0], ["const", 1], ["add", 0, 1]]);
    assert_eq!(run(double, shifted)["counterexample"], json!([0]));
    let bias = |k| {
        json!([
            ["arg", 0],
            ["const", k],
            ["mul", 0, 1],
            ["const", u64::MAX],
            ["add", 2, 3]
        ])
    };
    assert_eq!(run(bias(2), bias(3))["equal"], true);
    let mut a = Agent::open(None).unwrap();
    let square = json!([["arg", 0], ["mul", 0, 0]]);
    a.tool(&json!({"call":"compile","args":square}));
    a.tool(&json!({"call":"compile","args":[["arg",0]]}));
    let v = a.tool(&json!({"call":"compare","ref":1,"args":[2]}));
    let result = &v["data"][0];
    assert_eq!(result["method"], "QF_BV");
    assert_eq!(result["equal"], false);
    assert!(result["counterexample"][0].as_u64().unwrap() > 1);
    a.tool(&json!({"call":"compile","args":[["arg",0],["const",1],["add",0,1],["const",0],["mul",2,3]]}));
    a.tool(&json!({"call":"compile","args":[["arg",0],["const",0],["mul",0,1]]}));
    let z = a.tool(&json!({"call":"compare","ref":4,"args":[5]}));
    assert_eq!(z["data"][0]["counterexample"], json!([u64::MAX]));
}
