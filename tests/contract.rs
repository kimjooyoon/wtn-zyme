use serde_json::json;
use wtn_zyme::{compile, frontier};
const GATE: &[u8] = include_bytes!("../fixtures/gate.z");
#[test]
fn specialize() {
    let p = compile(GATE).unwrap();
    assert_eq!(p.reads(), ["balance ann"]);
    for n in [49, 50] {
        let v = p.eval(&[json!({"who":"ann","has":n})]).unwrap();
        assert_eq!(v[0], json!([0, n]));
        let next: Vec<u8> = serde_json::from_value(v[1][1].clone()).unwrap();
        assert_eq!(
            compile(&next).unwrap().reads(),
            [if n == 49 {
                "phase_totals"
            } else {
                "offers ann"
            }]
        );
    }
    assert!(p.eval(&[]).is_err());
    for v in [
        json!({"who":"bob","has":1}),
        json!({"error":1}),
        json!({"who":"ann","has":-1}),
    ] {
        assert!(p.eval(&[v]).is_err())
    }
}
#[test]
fn staged() {
    let p = compile(&[129, 131, 3, 2, 0, 130, 34, 9, 48]).unwrap();
    assert_eq!(p.eval(&[]).unwrap(), [json!([0, 8])]);
    let p = compile(&[3, 2, 0, 129, 130, 3, 2, 0, 32, 48, 8, 50]).unwrap();
    assert_eq!(
        p.eval(&[]).unwrap()[0],
        json!([2, compile(&[131, 48]).unwrap().artifact()])
    );
    assert_eq!(
        compile(&[3, 2, 0, 130, 48, 7]).unwrap().eval(&[]).unwrap(),
        [json!([0, 2])]
    );
    assert!(compile(&[3, 1, 0, 0, 50]).unwrap().eval(&[]).is_err());
}
#[test]
fn share() {
    let p = compile(&[18, 129, 32, 48, 18, 129, 32, 48]).unwrap();
    assert_eq!(p.reads(), ["phase_totals"]);
    assert_eq!(p.artifact()[2].as_array().unwrap().len(), 3);
    assert_eq!(
        p.eval(&[json!({"day":2})]).unwrap(),
        [json!([0, 3]), json!([0, 3])]
    );
    assert!(p.eval(&[json!({"day":u64::MAX})]).is_err())
}
#[test]
fn reject() {
    for src in [
        &[0][..],
        &[1],
        &[2, 1, 10, 16, 48],
        &[2, 1, 35, 17, 48],
        &[3, 255, 255],
        &[4],
        &[130, 16],
        &[128, 129, 33, 48],
        &[18, 3, 0, 0, 9],
        &[128],
        &[],
    ] {
        assert!(compile(src).is_err())
    }
    let mut q = vec![128, 48];
    for _ in 0..4 {
        let mut x = vec![255, 3, q.len() as u8, 0];
        x.extend(q);
        x.push(9);
        q = x;
    }
    assert!(compile(&q).is_err());
    let mut q = vec![128, 48];
    for _ in 0..33 {
        let mut x = vec![3, q.len() as u8, 0];
        x.extend(q);
        x.push(7);
        q = x;
    }
    assert!(compile(&q).is_err())
}
#[test]
fn prefixes() {
    for i in 0..=GATE.len() {
        if let Ok(v) = frontier(&GATE[..i]) {
            assert_eq!(v[2], compile(&GATE[..i]).is_ok());
            if i < GATE.len() {
                assert!(v[1].as_array().unwrap().contains(&json!(GATE[i].min(128))))
            }
        }
    }
}
#[test]
fn prune() {
    let p = compile(&[18, 6, 2, 1, 97, 16, 48]).unwrap();
    assert_eq!(p.reads(), ["balance a"]);
    assert_eq!(
        p.eval(&[json!({"who":"a","has":5})]).unwrap(),
        [json!([0, 5])]
    );
}
