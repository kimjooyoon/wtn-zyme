#[test]
fn qualified_ids_are_exact_exported_keys_without_fuzzy_or_foreign_fallback() {
    let mut a = fresh();
    for (name, kind) in Agent::source_features().unwrap() {
        let key = format!("wtn-zyme#{name}");
        let row = all(&mut a, json!(["show", key]));
        assert_eq!(row[0][1], name);
        assert_eq!(row[0][3], kind);
        assert_eq!(row, all(&mut a, json!(["show", name])));
    }
    for key in [
        "wtn#compile",
        "wtn-zyme#COMPILE",
        " wtn-zyme#compile",
        "wtn-zyme#compile ",
        "wtn-zyme#compile#x",
        "wtn-zyme#",
        "wtn-zyme#host_authority",
        "wtn-zyme#recovery_step",
    ] {
        assert_eq!(
            all(&mut a, json!(["show", key])),
            vec![json!([0, "unknown"])]
        );
        assert_eq!(
            all(&mut a, json!(["guard", key, "available"]))[0][2],
            "unknown"
        );
    }
    let key = "wtn-zyme#recovery_step.receipt_scope_match";
    assert_eq!(
        all(&mut a, json!(["guard", key, "available"])),
        vec![json!([1, 1])]
    );
    assert_eq!(
        all(&mut a, json!(["edges", key])),
        all(&mut a, json!(["edges", 751]))
    );
}
