use super::*;

pub(super) fn generate(base: &Path) -> Result<Value> {
    let dir = base.join("bytes");
    fs::create_dir(dir.join("rust"))?;
    let out = dir.join("LivePrice.lean");
    if out.try_exists()? || out.is_symlink() {
        return Err("price_output".into());
    }
    run(
        Command::new("sh")
            .env_remove("ZYME")
            .env("CARGO_NET_OFFLINE", "true")
            .env("CARGO_BUILD_BUILD_DIR", dir.join("rust"))
            .args([
                "-eu",
                "-c",
                r#". proof/induction/price/run.sh
generate_price "$1""#,
                "price",
            ])
            .arg(&dir)
            .stdout(Stdio::from(io::stderr())),
        "price_runner",
    )?;
    Ok(json!({"v":1,"module":"LivePrice","sha256":digest(&out)?}))
}

#[test]
fn price_never_runs_from_a_previous_build_or_replaces_prior_evidence() {
    let base = env::temp_dir().join(format!("price-runner-{}", std::process::id()));
    fs::create_dir(&base).unwrap();
    let dir = base.join("bytes");
    fs::create_dir(&dir).unwrap();
    let out = dir.join("LivePrice.lean");
    fs::write(&out, b"previous").unwrap();
    assert_eq!(generate(&base).unwrap_err().to_string(), "price_output");
    assert_eq!(fs::read(&out).unwrap(), b"previous");
    fs::remove_file(&out).unwrap();
    assert!(generate(&base).is_err());
    assert!(!out.exists());
    fs::remove_dir(dir.join("rust")).unwrap();
    fs::remove_dir(dir).unwrap();
    fs::remove_dir(base).unwrap();
}
