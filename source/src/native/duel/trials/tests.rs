use super::*;

#[test]
fn paired_head_totals_cannot_mask_reordering_or_wrap() -> Result<()> {
    let a = vec![[0, 0, 12, 41, 6, 21]; PAIRS];
    let mut b = vec![[0, 0, 31, 17, 11, 32]; PAIRS];
    assert_eq!(join(&a, &b)?[0], [0, 0, 43, 41, 17, 32]);
    b[5][1] = 1;
    assert!(join(&a, &b).is_err());
    b[5][1] = 0;
    b[5][4] = u64::MAX;
    assert!(join(&a, &b).is_err());
    Ok(())
}

#[test]
fn execution_identity_covers_both_series_and_binaries() -> Result<()> {
    let raw = json!({"bins":[1,2],"meter":3,"paired":4,"gather":5,"review":6,"samples":7});
    let binding = json!([[8, 9, 10, 11]]);
    let expected = seal(&binding, "arm64_apple", &raw)?;
    let mut joined = raw.clone();
    joined["close"] = json!([12]);
    assert!(seal(&binding, "arm64_apple", &joined).is_err());
    joined["flights"] = json!([14]);
    let current = seal(&binding, "arm64_apple", &joined)?;
    assert_ne!(current, expected);
    for field in ["close", "flights", "gather", "paired"] {
        let mut changed = joined.clone();
        changed[field] = json!([]);
        assert_ne!(seal(&binding, "arm64_apple", &changed)?, current);
    }
    assert_ne!(expected, seal(&binding, "arm64_linux", &raw)?);
    assert_ne!(expected, seal(&json!([]), "arm64_apple", &raw)?);
    for path in [
        "/bins/0", "/bins/1", "/meter", "/paired", "/gather", "/review", "/samples",
    ] {
        let mut bad = raw.clone();
        *bad.pointer_mut(path).unwrap() = json!(0);
        assert_ne!(expected, seal(&binding, "arm64_apple", &bad)?);
    }
    Ok(())
}
