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
