use super::*;
use std::{os::unix::fs::symlink, path::PathBuf};

struct Temp(PathBuf);
impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
fn temp(label: &str) -> Result<Temp> {
    let path = env::temp_dir().join(format!("zyme-test-refs-{label}-{}", std::process::id()));
    fs::create_dir(&path)?;
    Ok(Temp(path))
}
fn spec() -> Value {
    json!([
        "a".repeat(40),
        "b".repeat(64),
        "c".repeat(64),
        "d".repeat(64),
        "arm64_linux"
    ])
}
fn ticket(scope: &Value, bytes: &Pair) -> Result<Value> {
    let key = select(scope, &json!([null, 99, null]))?;
    Ok(json!([
        ["0".repeat(40), 30, 1],
        40,
        "e".repeat(64),
        key[2],
        100,
        checks(bytes)
    ]))
}
#[test]
fn approval_does_not_follow_links_accept_swaps_or_promote_partial_files() -> Result<()> {
    let temp = temp("files")?;
    let stage = temp.0.join("stage");
    let cache = temp.0.join("cache");
    let data = [b"wtn".to_vec(), b"wtn_trial".to_vec()];
    let scope = spec();
    let prior = ticket(&scope, &data)?;
    let attempt = |at| offer(&scope, prior.clone(), at, &cache, &stage);
    assert_eq!(attempt(101)?[2][3], 5);
    write(&cache, &data, false)?;
    assert_eq!(offer(&scope, Value::Null, 101, &cache, &stage)?[2][3], 1);
    assert_eq!(attempt(3700)?[2][3], 4);
    assert_eq!(attempt(99)?[2][3], 3);
    let file = cache.join("wtn-trial");
    fs::remove_file(&file)?;
    fs::write(temp.0.join("trial"), &data[1])?;
    symlink(temp.0.join("trial"), &file)?;
    assert_eq!(attempt(102)?[2][3], 5);
    fs::remove_file(&file)?;
    fs::write(&file, b"tr")?;
    assert_eq!(attempt(103)?[2][3], 6);
    fs::write(&file, [])?;
    assert_eq!(attempt(104)?[2][3], 5);
    write(&cache, &[data[1].clone(), data[0].clone()], false)?;
    assert_eq!(attempt(105)?[2][3], 6);
    assert!(!stage.try_exists()?);
    write(&cache, &data, false)?;
    let outcome = attempt(3699)?;
    assert_eq!(outcome[2][3], 0);
    assert!(attempt(3699).is_err());
    fs::write(cache.join("wtn"), "post_read")?;
    assert_eq!(files(&stage)?, data);
    Ok(())
}
#[test]
fn proof_receipt_binds_clock_run_policy_and_measured_wtn() -> Result<()> {
    let scope = spec();
    let bytes = [b"wtn".to_vec(), b"trial".to_vec()];
    let digests = checks(&bytes);
    let obs = json!([ticket(&scope, &bytes)?, 200, digests]);
    let rule = select(&scope, &obs)?;
    let proof = proof::run(&scope, true)?;
    assert_eq!(proof[1], 192);
    let r = json!(["original", [scope, obs, rule], 201, digests, true, proof]);
    let replay = |v: &Value| verify(v, &scope[0], &digests[0], "arm64_linux", 31);
    let p = replay(&r)?;
    assert_eq!(p[2]["used"], true);
    assert_eq!(p[2]["measurement_reuse"], false);
    assert!(verify(&r, &scope[0], &digests[0], "arm64_linux", 30).is_err());
    assert!(verify(&r, &scope[0], &digests[0], "arm64_apple", 31).is_err());
    assert!(verify(&r, &scope[0], &digests[1], "arm64_linux", 31).is_err());
    for path in [
        "/0", "/1/0/1", "/1/1/0/3", "/1/1/2/1", "/1/2/2", "/1/2/3", "/2", "/3/0", "/3/1", "/4",
        "/5/1",
    ] {
        let mut changed = r.clone();
        *changed.pointer_mut(path).unwrap() = Value::Null;
        assert!(replay(&changed).is_err(), "{path}");
    }
    let mut expired = r;
    expired[2] = json!(3700);
    assert!(replay(&expired).is_err());
    Ok(())
}

#[test]
fn only_the_bounded_push_base_can_supply_an_earlier_artifact() -> Result<()> {
    let [a, b, c] = ["1", "2", "3"].map(|s| s.repeat(40));
    let seal = wtn_zyme::span::select(&json!([a, c]), &json!([[c, b], [b, a]])).unwrap();
    let mut binding = json!({"pins":[null,null,null,["wtn-zyme",c]],"push":seal});
    let mut row = json!(["scale","original",{"prior":[[a,1001,1]]}]);
    bind(&mut row, &binding)?;
    assert_eq!(row[2]["push"], seal);
    for other in [b.clone(), c.clone(), "4".repeat(40)] {
        row[2]["prior"][0][0] = json!(other);
        assert!(bind(&mut row, &binding).is_err());
    }
    row[2]["prior"][0][0] = json!(a);
    binding["pins"][3][1] = json!(b);
    assert!(bind(&mut row, &binding).is_err());
    binding["push"] = Value::Null;
    assert!(bind(&mut row, &binding).is_err());
    row[2]["prior"] = Value::Null;
    bind(&mut row, &binding)?;
    assert!(row[2]["push"].is_null());
    Ok(())
}
