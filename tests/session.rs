use serde_json::{Value, json};
use wtn_zyme::{Session, compile, frontier};
const CAPTURE: &[u8] = include_bytes!("../fixtures/capture.z");

#[test]
fn lift_uses_literal_encoding() {
    let p = compile(&[18, 3, 1, 0, 48, 51]).unwrap();
    assert_eq!(p.artifact()[0], 2);
    assert_eq!(compile(&[128, 48]).unwrap().artifact()[0], 1);
    for n in [0u64, 1, 127, 128, 255, 65536, u64::MAX] {
        let out = p.eval(&[json!({"day":n})]).unwrap();
        let bytes: Vec<u8> = serde_json::from_value(out[0][1].clone()).unwrap();
        assert_eq!(bytes.len(), if n < 128 { 2 } else { 10 });
        assert_eq!(compile(&bytes).unwrap().eval(&[]).unwrap(), [json!([0, n])]);
    }
    let bad = compile(&[18, 3, 2, 0, 129, 33, 51]).unwrap();
    assert_eq!(bad.eval(&[json!({"day":0})]), Err((7, 2)));
    assert_eq!(bad.eval(&[json!({"day":1})]), Err((8, 3)));
    assert!(compile(&[2, 1, 97, 3, 1, 0, 48, 51]).is_err());
    let f = frontier(&[18, 3, 1, 0, 48]).unwrap();
    assert!(f[1].as_array().unwrap().contains(&json!(51)));
}

#[test]
fn explicit_handoff_and_recovery() {
    let mut s = Session::default();
    assert_eq!(
        s.request(&json!([0, CAPTURE])).unwrap(),
        json!([0, 1, ["balance ann"]])
    );
    assert_eq!(
        s.request(&json!([1,1,[{"who":"ann","has":100}]])).unwrap(),
        json!([1, 2, [[1, [228, 2, 3, 97, 110, 110, 16, 5, 33, 48]]]])
    );
    assert_eq!(s.request(&json!([2, 1, 0])), Err((14, 0)));
    assert_eq!(s.request(&json!([2, 2, 1])), Err((15, 1)));
    assert!(s.request(&json!([0, [256]])).is_err());
    assert!(s.request(&json!([3, [18]])).is_ok());
    assert_eq!(
        s.request(&json!([2, 2, 0])).unwrap(),
        json!([0, 3, ["balance ann"]])
    );
    assert_eq!(s.request(&json!([2, 3, 0])), Err((15, 0)));
    assert_eq!(
        s.request(&json!([1,3,[{"who":"ann","has":99}]])),
        Err((7, 2))
    );
    assert_eq!(
        s.request(&json!([1,3,[{"who":"ann","has":117}]])).unwrap(),
        json!([1, 4, [[0, 17]]])
    );
    assert_eq!(s.request(&json!([2, 4, 0])), Err((15, 0)));
}
#[test]
fn selected_only_cache() {
    let p = compile(&[18, 129, 35, 3, 2, 0, 129, 48, 3, 1, 0, 0, 49]).unwrap();
    for _ in 0..3 {
        assert_eq!(
            p.eval(&[json!({"day":1})]).unwrap(),
            [json!([1, [129, 48]])]
        );
        assert_eq!(p.eval(&[json!({"day":0})]), Err((0, 0)));
    }
}
#[test]
fn cached_work_counts_against_budget() {
    let mut q = vec![1];
    q.extend(4096u64.to_le_bytes());
    q.extend([3, 5, 0, 255, 3, 0, 0, 9, 9, 128, 48]);
    let mut src = Vec::new();
    for _ in 0..2 {
        src.extend([128, 128, 35, 3, q.len() as u8, 0]);
        src.extend(&q);
        src.extend([3, 0, 0, 49]);
    }
    let p = compile(&src).unwrap();
    for _ in 0..2 {
        assert_eq!(p.eval(&[]), Err((4, q.len())))
    }
}
#[test]
fn stream_recovers_after_bad_frames() {
    use std::{
        io::Write,
        process::{Command, Stdio},
    };
    let mut child = Command::new(env!("CARGO_BIN_EXE_wtn-zyme"))
        .arg("0")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(b"?\n[0,[129,48]]\n[1,0,[]]\n[1,1,[]]\n")
        .unwrap();
    let out = child.wait_with_output().unwrap();
    assert!(out.status.success());
    let frames: Vec<Value> = serde_json::Deserializer::from_slice(&out.stdout)
        .into_iter()
        .collect::<Result<_, _>>()
        .unwrap();
    assert_eq!(
        frames,
        [
            json!([-1, 13, 0]),
            json!([0, 1, []]),
            json!([-1, 14, 0]),
            json!([1, 2, [[0, 1]]])
        ]
    );
}
