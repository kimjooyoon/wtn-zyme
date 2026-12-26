use serde_json::{Value, json};
use std::{
    io::Write,
    process::{Command, Stdio},
};
use wasmparser::{Operator, Parser, Payload};
use wtn_zyme::compile;

fn matrix() -> Vec<Vec<u8>> {
    let mut src = vec![];
    for op in 32..=46 {
        let mut bytes = vec![10, 0, 10, 1];
        match op {
            41 | 42 | 46 => bytes.extend([35, 10, 0, 10, 1, 40]),
            45 => bytes.extend([35, 10, 0]),
            _ => {}
        }
        bytes.extend([
            op,
            if matches!(op, 35 | 40..=42 | 46) {
                54
            } else {
                48
            },
        ]);
        src.push(bytes);
    }
    src.extend([
        vec![10, 0, 4, 34, 48],
        vec![
            10, 0, 10, 1, 32, 48, 10, 0, 10, 1, 38, 48, 10, 0, 10, 1, 33, 48,
        ],
        vec![10, 0, 10, 1, 44, 4, 48, 129, 35, 54],
        vec![10, 0, 1, 255, 255, 255, 255, 255, 255, 255, 255, 44, 48],
        vec![10, 0, 18, 35, 54],
        vec![128, 48],
    ]);
    src
}

fn pipe(cmd: &str, args: &[&str], data: &[u8]) -> Vec<u8> {
    let mut child = Command::new(cmd)
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(data).unwrap();
    let result = child.wait_with_output().unwrap();
    assert!(
        result.status.success(),
        "{:?}",
        String::from_utf8_lossy(&result.stdout)
    );
    result.stdout
}

#[test]
fn obligations_and_non_equivalent_control() {
    for (id, src) in matrix().iter().enumerate() {
        let p = compile(src).unwrap();
        let wasm = p.wasm().unwrap();
        let q = p.obligation(&wasm).unwrap();
        assert_eq!(
            pipe("z3", &["-T:15", "-in"], q.as_bytes()),
            b"unsat\n",
            "{id}"
        );
    }
    let p = compile(&[10, 0, 10, 1, 32, 48]).unwrap();
    let mut wasm = p.wasm().unwrap();
    let mut index = None;
    for section in Parser::new(0).parse_all(&wasm) {
        if let Payload::CodeSectionEntry(body) = section.unwrap() {
            for x in body
                .get_operators_reader()
                .unwrap()
                .into_iter_with_offsets()
            {
                let (op, pos) = x.unwrap();
                if matches!(op, Operator::I64Add) {
                    index = Some(pos as usize)
                }
            }
        }
    }
    wasm[index.unwrap()] = 0x7d;
    let q = p.obligation(&wasm).unwrap();
    assert_eq!(pipe("z3", &["-T:15", "-in"], q.as_bytes()), b"sat\n");
    assert!(p.obligation(&wasm[..5]).is_err());
}

#[test]
fn emitted_functions_match_independent_engine() {
    let mut all = vec![];
    let mut count = 0;
    let mut seed = 12345u64;
    let edge = [
        0u64,
        1,
        2,
        3,
        127,
        128,
        255,
        1 << 32,
        1 << 63,
        (1 << 63) - 1,
        u64::MAX - 1,
        u64::MAX,
    ];
    for src in matrix() {
        let p = compile(&src).unwrap();
        let wasm = p.wasm().unwrap();
        let mut trials = vec![];
        let custom = Parser::new(0)
            .parse_all(&wasm)
            .find_map(|s| match s.unwrap() {
                Payload::CustomSection(c) if c.name() == "0" => Some(c.data()),
                _ => None,
            })
            .unwrap();
        assert_eq!(rmp_serde::from_slice::<Value>(custom).unwrap(), p.graph());
        let mut pairs: Vec<_> = edge
            .iter()
            .flat_map(|x| edge.iter().map(move |y| [*x, *y]))
            .collect();
        for _ in 0..64 {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1);
            pairs.push([seed, seed.rotate_left(23)])
        }
        for pair in pairs {
            let (params, rest) = pair.split_at(p.arity());
            let args = &pair[..p.arity() + p.reads().len()];
            let reads: Vec<_> = rest
                .iter()
                .take(p.reads().len())
                .map(|v| json!({"day":v}))
                .collect();
            let mut out = vec!["0".to_string()];
            match p.eval_with(params, &reads) {
                Ok(values) => {
                    for v in values {
                        out.push(
                            if v[0] == 5 {
                                u64::from(v[1].as_bool().unwrap())
                            } else {
                                v[1].as_u64().unwrap()
                            }
                            .to_string(),
                        );
                    }
                }
                Err((7, i)) => {
                    out[0] = (i + 1).to_string();
                    out.resize(p.artifact()[3].as_array().unwrap().len() + 1, "0".into());
                }
                Err(e) => panic!("{e:?}"),
            }
            trials.push(json!([
                args.iter().map(u64::to_string).collect::<Vec<_>>(),
                out
            ]));
            count += 1;
        }
        all.push(json!([hex::encode(wasm), trials]));
    }
    let result = pipe(
        "node",
        &["verification/engine.mjs"],
        &serde_json::to_vec(&all).unwrap(),
    );
    assert_eq!(
        serde_json::from_slice::<Value>(&result).unwrap(),
        json!([21, count])
    );
}

#[test]
fn generated_code_has_no_dispatch_or_imports() {
    for src in [
        vec![2, 1, 97, 129, 64],
        vec![3, 2, 0, 129, 48, 50],
        vec![129, 3, 1, 0, 48, 51],
    ] {
        assert_eq!(compile(&src).unwrap().wasm().unwrap_err().0, 26);
    }
}

#[test]
fn program_equivalence_and_fault_domains() {
    let solve = |a: &[u8], b: &[u8]| {
        let p = compile(a).unwrap();
        let q = p.comparison(&compile(b).unwrap()).unwrap();
        pipe("z3", &["-T:15", "-in"], q.as_bytes())
    };
    let sum = &[10, 0, 10, 1, 32, 48];
    let max = &[10, 0, 10, 1, 37, 48];
    assert_eq!(solve(sum, &[10, 1, 10, 0, 32, 48]), b"unsat\n");
    assert_eq!(solve(max, sum), b"sat\n");
    assert_eq!(
        solve(&[10, 0, 4, 38, 48], &[10, 0, 10, 0, 40, 129, 45, 48]),
        b"sat\n"
    );
    assert_eq!(
        solve(&[10, 0, 4, 38, 48], &[10, 0, 4, 38, 128, 32, 48]),
        b"unsat\n"
    );
    for src in matrix() {
        if !src.contains(&18) {
            assert_eq!(solve(&src, &src), b"unsat\n")
        }
    }
    let p = compile(max).unwrap();
    assert_eq!(
        p.comparison(&compile(&[10, 0, 10, 1, 35, 54]).unwrap()),
        Err((3, 0))
    );
    assert_eq!(p.comparison(&compile(&[10, 0, 48]).unwrap()), Err((25, 1)));
    assert_eq!(p.comparison(&compile(&[18, 48]).unwrap()), Err((26, 0)));
}

#[test]
fn solver_guided_refinement() {
    let run = |v: Value| {
        let mut frame = vec![json!(37)];
        frame.extend_from_slice(v.as_array().unwrap());
        wtn_zyme::Agent::open(None)
            .unwrap()
            .request(&Value::Array(frame))
            .unwrap()
    };
    let fixture = serde_json::from_str::<Value>(include_str!("../ci/3.json")).unwrap();
    let result = run(fixture.clone());
    assert_eq!(result[1], 1);
    assert_eq!(result[2].as_array().unwrap().len(), 2);
    let witness = &result[2][0][3];
    assert_ne!(witness[1], witness[2]);
    assert!(result[2][1][3].is_null());
    assert_eq!(result[3][2][3], fixture[0]);
    assert_eq!(result[4].as_str().unwrap().len(), 64);
    let mut bounded = fixture;
    bounded[4] = json!(3);
    assert_eq!(run(bounded)[1], 0);
    let bool_fn = run(json!([
        [10, 0, 10, 1, 35, 54],
        [[3, 3], [0, 1]],
        [],
        [40, 35],
        100
    ]));
    assert_eq!(bool_fn[1], 1);
    assert_eq!(bool_fn[3][2][3], json!([10, 0, 10, 1, 35, 54]));
}

#[test]
fn refinement_is_discoverable_bounded_and_isolated() {
    let mut agent = wtn_zyme::Agent::open(None).unwrap();
    let before = agent.request(&json!([25])).unwrap();
    let page = agent
        .request(&json!([56, ["show", "counterexample synthesis"], 512]))
        .unwrap();
    let frame = &page[1]["data"][1]["example"];
    assert_eq!(frame[0], 37);
    let answer = agent.request(frame).unwrap();
    assert_eq!(answer[1], 1);
    assert_eq!(agent.request(&json!([25])).unwrap(), before);
    assert_eq!(agent.request(&json!([31, [frame]])), Err((36, 0)));
    let mut invalid = frame.clone();
    for bad in [json!(0), json!(100001), json!(true)] {
        invalid[5] = bad;
        assert_eq!(agent.request(&invalid), Err((27, 0)));
    }
    for bad in [json!([18, 48]), json!([10, 0, 48, 10, 1, 48])] {
        invalid = frame.clone();
        invalid[1] = bad;
        assert_eq!(agent.request(&invalid), Err((26, 0)));
    }
    let code: Vec<u8> = serde_json::from_value(answer[3][2][3].clone()).unwrap();
    let wasm = compile(&code).unwrap().wasm().unwrap();
    use sha2::{Digest, Sha256};
    assert_eq!(answer[4], hex::encode(Sha256::digest(wasm)));
}
