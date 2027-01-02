use super::*;

#[test]
fn kernel_discovery_requires_no_source_or_proof_payload() {
    let mut a = fresh();
    for term in ["blood-lean", "bloodlean", "blood_lean"] {
        assert_eq!(all(&mut a, json!(["search", term]))[0][1], "proof.blood");
    }
    for mode in 0..7 {
        let page=a.tool(&json!({"call":"task","args":["run","blood_lean",[mode]],"tokens":512,"remaining":2048}));
        assert!(
            page.get("next").is_none() && page.to_string().len() <= 512,
            "{page}"
        );
        let reply = &page["data"][0];
        assert_eq!(reply["dispatch"], false);
        assert_eq!(reply["authority"], "none");
        if mode == 3 {
            assert_eq!(reply["preview"]["lean_required"], false);
        }
    }
    assert!(Agent::preview_task(&json!("blood_lean"), &json!([7])).is_err());
    let g = json!([
        "guard",
        "checkpoint.succession",
        "uses",
        "proof.blood",
        "proof.blood",
        "checked_by",
        "ci/blood/Roots.lean",
        "proof.blood",
        "checked_by",
        "examples/blood/main.rs",
        "proof.blood",
        "excludes",
        "implicit_write"
    ]);
    assert_eq!(all(&mut a, g), [json!([1, 4])]);
}
