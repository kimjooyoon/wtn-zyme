use super::*;

#[test]
fn only_the_local_root_can_change() {
    let src = include_str!("../../../../bridge/Cargo.toml");
    let root = Path::new("/tmp/r elease");
    let s = manifest(root, src).unwrap();
    assert_eq!(s.replace("/tmp/r elease", ".."), src);
    assert!(manifest(root, &s).is_err());
    assert!(manifest(root, &src.repeat(2)).is_err());
    for bad in ["wtn", "/tmp/\n", "/tmp/\"", "/tmp/\\"] {
        assert!(manifest(Path::new(bad), src).is_err());
    }
}

#[test]
fn evidence_matches_the_compile_and_scope() {
    let proof = proof::verify(true).unwrap();
    assert_eq!(proof[1], 192);
    let d = |s: &str| s.repeat(64);
    let host = json!(["1".repeat(40), 2, 1, "arm64_apple", d("e")]);
    let p = json!([host, 1, 0, [d("1"), d("2"), d("3")], 0, 40, 10, d("4")]);
    let q = json!([host, 3]);
    let r = json!([host, 4, 1, [d("1"), d("5"), d("6")], 1, 30, 9, d("7")]);
    let v = json!([
        p,
        q,
        select(&p, &q).unwrap(),
        r,
        select(&p, &r).unwrap(),
        [7, "claim.compile", 0, 2, 3],
        proof
    ]);
    verify(&v).unwrap();
    for (path, value) in [
        ("/0/1", json!(4)),
        ("/1/1", json!(5)),
        ("/2/3", json!(4)),
        ("/3/6", json!(10)),
        ("/4/5", json!(false)),
        ("/5/1", json!("bridge.meter")),
        ("/5/2", json!(1)),
        ("/5/4", json!(0)),
        ("/6/1", json!(191)),
    ] {
        let mut changed = v.clone();
        *changed.pointer_mut(path).unwrap() = value;
        assert!(verify(&changed).is_err(), "{path}");
    }
}

#[test]
fn an_early_plan_cannot_reopen_an_expired_target() {
    let key = json!(["a".repeat(40), 13, 1, "arm64_linux", "f".repeat(64)]);
    let before = json!([
        key,
        2,
        0,
        ["1".repeat(64), "2".repeat(64), "3".repeat(64)],
        0,
        80,
        63,
        "4".repeat(64)
    ]);
    let early = prepare(before.clone(), key.clone(), 3).unwrap();
    assert_eq!(early[2][3], 0);
    assert!(prepare(early, key.clone(), 3602).is_err());
    assert!(entry(&["3".to_string(), String::new()]).is_err());
    for (clock, reason) in [(1, 2), (2, 0), (3601, 0), (3602, 3), (3603, 3)] {
        let row = prepare(before.clone(), key.clone(), clock).unwrap();
        assert_eq!(row[1], json!([key, clock]));
        assert_eq!(row[2][3], reason);
        assert_eq!(row[2][5], false);
    }
    let mut other = key;
    other[2] = json!(2);
    assert_eq!(prepare(before, other, 3).unwrap()[2][3], 1);
}

#[test]
fn cargo_layout_is_rooted_and_does_not_choose_a_binary_by_basename() -> Result<()> {
    let root = env::temp_dir().canonicalize()?.join(format!(
        "zyme-cargo-{}-{}",
        std::process::id(),
        SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos()
    ));
    fs::create_dir(&root)?;
    let target = root.join("target");
    let name = "libwtn_zyme-0123.rlib";
    for layout in ["release/deps", "build/release/deps", "release/deps/ab"] {
        let dir = target.join(layout);
        fs::create_dir_all(&dir)?;
        let file = dir.join(name);
        fs::write(&file, b"fixture")?;
        assert_eq!(digest(&file, &target, 0)?, hash(b"fixture"));
        assert!(digest(&file, &target, 3).is_err());
    }
    for dir in [
        root.join("release"),
        target.join("debug/deps"),
        root.join("target-prefix/release"),
    ] {
        fs::create_dir_all(&dir)?;
        let file = dir.join(name);
        fs::write(&file, b"fixture")?;
        assert!(digest(&file, &target, 0).is_err());
    }
    let exe = target.join("release/wtn-zyme-bridge");
    fs::write(&exe, b"executable")?;
    assert_eq!(digest(&exe, &target, 3)?, hash(b"executable"));
    let link = target.join("release/indirect");
    std::os::unix::fs::symlink(root.join("release"), &link)?;
    assert!(digest(&link.join(name), &target, 0).is_err());
    let symlink = target.join("release").join(name);
    std::os::unix::fs::symlink(target.join("release/deps").join(name), &symlink)?;
    assert!(digest(&symlink, &target, 0).is_err());
    fs::remove_dir_all(root)?;
    Ok(())
}
