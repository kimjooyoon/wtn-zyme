use super::*;
use crate::{
    Graph,
    native::duel::{launch, scale::build},
};
use std::os::unix::fs::symlink;

fn identity() -> Value {
    let origin = crate::record::record(ORIGINAL).unwrap();
    json!([
        origin["pins"][0],
        origin["pins"][1],
        hash(ORIGINAL),
        hash(b"compiler"),
        "arm64_linux"
    ])
}

#[test]
fn only_verified_fresh_bytes_enter_the_temporary_checkout() -> Result<()> {
    let tmp = launch::fresh(b"")?;
    let dir = tmp.0.join("slot");
    let root = tmp.0.join("checkout");
    let load = |now| Cache::load(&root, dir.clone(), identity(), now);
    let cold = load(100)?;
    assert_eq!(cold.decision[3], 2);
    cold.save(b"state", b"index", 100)?;
    let mut other = identity();
    other[3] = json!(hash(b"tool"));
    assert_eq!(Cache::load(&root, dir.clone(), other, 101)?.decision[3], 1);
    assert_eq!(load(99)?.decision[3], 3);
    assert_eq!(load(3700)?.decision[3], 4);
    let file = dir.join(SLOT);
    let mut bytes = fs::read(&file)?;
    for n in 0..bytes.len() {
        assert!(unpack(&bytes[..n], 102).is_none_or(|(seen, _, _)| seen[3] != seen[4]));
    }
    bytes[HEADER + 2] ^= 1;
    fs::write(&file, bytes)?;
    assert_eq!(load(101)?.decision[3], 5);
    fs::remove_file(&file)?;
    let outer = tmp.0.join("outside");
    fs::write(&outer, b"intact")?;
    symlink(&outer, &file)?;
    assert_eq!(load(101)?.decision[3], 2);
    cold.save(b"state", b"index", 100)?;
    assert_eq!(fs::read(outer)?, b"intact");
    assert!(!root.exists());
    let hot = load(3699)?;
    assert_eq!(hot.decision[3], 0);
    assert_eq!(fs::read(root.join("target/map.state"))?, b"state");
    assert_eq!(fs::read(root.join("target/map.scip"))?, b"index");
    assert!(load(3699).is_err());
    let alias = tmp.0.join("alias");
    symlink(&dir, &alias)?;
    assert!(Cache::load(&root, alias, identity(), 100).is_err());
    Ok(())
}

fn receipt(reused: bool) -> Result<Value> {
    let scope = identity();
    let sum = hash(b"index");
    let key = select(&scope, &Value::Null)?;
    let seen = if reused {
        json!([key[2], 1, 2, sum, sum])
    } else {
        Value::Null
    };
    let built = if reused { json!({}) } else { json!({"wtn":7}) };
    let phases = json!({"indexed":built,"answers":42,"bytes":5,"index":10,"read":1});
    Ok(json!([
        scope,
        seen,
        select(&scope, &seen)?,
        phases,
        sum,
        reused.then_some(&sum),
        proof::run(&scope, false)?
    ]))
}

#[test]
fn stale_or_unobserved_reuse_is_not_evidence() -> Result<()> {
    let hot = receipt(true)?;
    assert_eq!(verify(&hot)?[2]["queries"], 42);
    let mut bad = vec![];
    for k in 0..7 {
        let mut r = hot.clone();
        r[k] = Value::Null;
        bad.push(r);
    }
    let mut expired = hot.clone();
    expired[1][2] = 3700.into();
    bad.push(expired);
    let mut count = hot.clone();
    count[3]["answers"] = 41.into();
    bad.push(count);
    let mut proof = hot.clone();
    proof[6][1] = 0.into();
    bad.push(proof);
    let mut changed = hot;
    changed[4] = json!(hash(b"other"));
    bad.push(changed);
    let mut ghost = receipt(false)?;
    ghost[3]["indexed"] = json!({});
    bad.push(ghost);
    for r in bad {
        assert!(verify(&r).is_err());
    }
    Ok(())
}

#[test]
fn build_replay_requires_warm_equality_and_retains_historical_holds() -> Result<()> {
    let initial = receipt(false)?;
    let repeat = receipt(true)?;
    let labels = [
        "bridge.test",
        "bridge.meter",
        "wtn.reference",
        "formal.build",
        "formal.index",
        "formal.reuse",
    ];
    let rows = labels
        .into_iter()
        .enumerate()
        .map(|(i, label)| json!([i + 1, label, 0, 20, 400]))
        .collect::<Vec<_>>();
    let flags = json!([false, true, false, true]);
    let view = |rows: Vec<Value>| {
        let g = Graph {
            ledger: Some(json!(rows)),
            ..Default::default()
        };
        super::super::view::query(&g, &[json!("index")]).unwrap()
    };
    assert_eq!(
        view(build::verify(&json!([&rows[..3], flags]), 1)?)[0][0],
        "hold"
    );
    let warm = view(build::verify(&json!([&rows[..5], flags, repeat]), 1)?);
    assert_eq!(warm.len(), 4);
    assert_eq!(warm.last().unwrap()[2]["reused"], true);
    let pair = json!([rows, flags, initial, repeat]);
    let both = view(build::verify(&pair, 1)?);
    assert_eq!(both.len(), 5);
    assert_eq!(both.last().unwrap()[2]["repeat"]["queries"], 42);
    assert!(build::verify(&json!([&rows[..5], flags, initial]), 1).is_err());
    assert!(build::verify(&json!([rows, flags, repeat, repeat]), 1).is_err());
    for k in ["bytes", "answers"] {
        let mut altered = pair.clone();
        altered[3][3][k] = 99.into();
        assert!(build::verify(&altered, 1).is_err());
    }
    let mut mismatch = pair;
    mismatch[2][4] = json!(hash(b"other"));
    assert!(build::verify(&mismatch, 1).is_err());
    Ok(())
}

#[test]
fn proof_appends_implementation_equivalence_to_the_shared_trace() -> Result<()> {
    let scope = identity();
    let result = proof::run(&scope, true)?;
    assert_eq!(result, proof::run(&scope, false)?);
    assert_eq!(result[1], 28);
    Ok(())
}
