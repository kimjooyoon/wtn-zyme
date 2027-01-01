use super::*;

#[test]
fn no_bytes_are_ignored_or_double_counted() -> Result<()> {
    let bytes = *b"abcdefghijklmnop";
    let split = |data: &[u8]| partition(data, "elf", &mut [(8, 4, 1), (3, 2, 0), (13, 1, 6)]);
    let start = split(&bytes)?;
    for (i, name) in [
        "outside", "outside", "outside", "text", "text", "outside", "outside", "outside", "rodata",
        "rodata", "rodata", "rodata", "outside", "build_id", "outside", "outside",
    ]
    .into_iter()
    .enumerate()
    {
        let mut altered = bytes;
        altered[i] ^= 1;
        let a = json!([hash(&bytes), null, null, start]);
        let b = json!([hash(&altered), null, null, split(&altered)?]);
        let mut holds = vec![];
        assert_eq!(drift(&a, &b, [16, 16], &mut holds)?, Some(vec![name]));
        assert_eq!(holds, ["executable"]);
    }
    for row in [
        (3, 2, 1),
        (15, 2, 2),
        (u64::MAX, 1, 1),
        (12, 0, 1),
        (12, u64::MAX, 1),
        (9, 1, N),
    ] {
        assert!(partition(&bytes, "elf", &mut [(2, 3, 0), row]).is_err());
    }
    Ok(())
}

#[test]
fn inconsistent_profiles_are_never_used_as_build_equivalence() -> Result<()> {
    let raw = b"abcd";
    let profile = partition(raw, "mach", &mut [(1, 1, 0)])?;
    for (key, bad) in [
        ("/0", json!(2)),
        ("/1", json!("x86")),
        ("/2", json!(0)),
        ("/3", Value::Null),
        ("/4/0/1", json!(hash(&[]))),
        ("/4/1/1", json!(hash(raw))),
        ("/4/9/0", json!(u64::MAX)),
        ("/4/3", json!([])),
        ("/4", json!([])),
    ] {
        let mut v = profile.clone();
        *v.pointer_mut(key).unwrap() = bad;
        assert!(check(&v).is_err(), "{key}");
    }
    let a = json!([hash(raw), null, null, profile]);
    let mut b = a.clone();
    b[3][3] = json!(hash(b"other"));
    let mut holds = vec![];
    assert_eq!(drift(&a, &b, [4; 2], &mut holds)?, Some(vec!["layout"]));
    assert_eq!(holds, ["image_parts"]);
    assert!(changed(&a, &a, [3, 4]).is_err());
    b[3] = profile;
    b[0] = json!(hash(b"abce"));
    assert_eq!(changed(&a, &b, [4; 2])?, Some(vec!["unclassified"]));
    Ok(())
}

#[test]
fn local_arm_binary_has_text_and_no_unaccounted_bytes() -> Result<()> {
    assert!(capture(b"").is_err());
    assert!(capture(&[0xff; 128]).is_err());
    let raw = std::fs::read(std::env::current_exe()?)?;
    assert!(
        capture_build(
            &raw,
            &raw,
            &Value::Null,
            &Value::Null,
            &Value::Null,
            &Value::Null
        )
        .is_err()
    );
    let v = capture(&raw)?;
    assert_eq!(
        v[1],
        if cfg!(target_os = "macos") {
            "mach"
        } else {
            "elf"
        }
    );
    assert_eq!(v[2], raw.len());
    assert!(v[4][0][0].as_u64().unwrap() > 0);
    assert!(v.to_string().len() < 1024);
    Ok(())
}
