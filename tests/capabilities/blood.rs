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
        if mode == 4 {
            let trust = &reply["preview"];
            assert_eq!(trust["verifier"], "blood-lean");
            assert_eq!(trust["verifier_tests"], "upstream_only");
            assert_eq!(trust["replay"], "product_proof");
            assert_eq!(trust["fallback"], false);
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

fn read(a: &mut Agent, arg: Value) -> Value {
    let page = a.tool(
        &json!({"call":"task","args":["run","blood_lean",[arg]],"tokens":512,"remaining":2048}),
    );
    assert!(
        page.get("next").is_none() && page.to_string().len() <= 512,
        "{page}"
    );
    let item = &page["data"][0];
    assert_eq!(item["dispatch"], false, "{page}");
    assert_eq!(item["authority"], "none");
    assert_eq!(item["preview"]["status"], "index_only");
    item["preview"].clone()
}

fn collect(a: &mut Agent, mut args: Value) -> Vec<Value> {
    let mut rows = vec![];
    let end = args.as_array().unwrap().len() - 1;
    loop {
        args[end] = json!(rows.len());
        let page = read(a, args.clone());
        let incoming = page["rows"].as_array().unwrap();
        rows.extend(incoming.iter().cloned());
        if page["next"].is_null() {
            assert_eq!(page["total"], rows.len());
            return rows;
        }
        assert!(!incoming.is_empty());
        assert_eq!(page["next"], rows.len());
    }
}

#[test]
fn prior_coverage_is_discoverable_without_starting_a_checker() {
    let mut a = fresh();
    let menu = read(&mut a, json!([]));
    assert!(
        menu["ops"]
            .as_array()
            .unwrap()
            .contains(&json!(["coverage", "scope"]))
    );
    for (scope, roots, pin) in wtn_zyme::blood_scopes() {
        let plan = read(&mut a, json!(["coverage", scope]));
        assert_eq!(plan["index_sha256"], pin);
        assert_eq!(plan["roots"], roots);
        assert_eq!(plan["argv"][9], scope);
        assert_eq!(plan["replay"], false);
        assert!(plan["current"].is_null());
    }
    for bad in [
        json!(["coverage", "not_a_group"]),
        json!(["coverage", "../pattern"]),
        json!(["coverage", "pattern", 1]),
    ] {
        assert!(Agent::preview_task(&json!("blood_lean"), &json!([bad])).is_err());
    }
}

#[test]
fn edited_sources_have_one_sorted_scope_set_and_an_explicit_local_plan() {
    use std::collections::BTreeSet;
    let mut a = fresh();
    let discovery = read(&mut a, json!([]));
    assert!(
        discovery["ops"]
            .as_array()
            .unwrap()
            .contains(&json!(["edits"]))
    );
    let plan = read(&mut a, json!(["edits"]));
    assert_eq!(plan["plan"], json!(["sh", "ci/blood/check.sh", "edits"]));
    assert_eq!(
        plan["run"],
        json!(["sh", "ci/blood/check.sh", "edits", "NEW_DIR"])
    );
    let p = "proof/ledger/Book.lean";
    let q = "proof/ledger/CommitView.lean";
    let r = "wtn/Chain.lean";
    let mut expected = BTreeSet::new();
    for path in [p, q, r] {
        for row in collect(&mut a, json!(["impact", path, 0])) {
            expected.insert(row[0].as_str().unwrap().to_owned());
        }
    }
    for batch in [vec![p, q, r], vec![q, p, q, r, p], vec![r, q, p]] {
        let rows = collect(&mut a, json!(["impact", batch, 0]));
        assert_eq!(
            rows,
            expected.iter().map(|s| json!([s])).collect::<Vec<_>>()
        );
    }
}

#[test]
fn bounded_proof_queries_preserve_every_module_and_edge_in_both_directions() {
    use std::collections::{BTreeMap, BTreeSet};
    let mut a = fresh();
    let counts = read(&mut a, json!([]));
    let groups = collect(&mut a, json!(["groups", 0]));
    assert_eq!(counts["groups"], groups.len());
    let mut paths = BTreeMap::new();
    let mut roots = 0;
    for group in groups {
        let members = collect(&mut a, json!(["members", group[0], 0]));
        roots += group[2].as_u64().unwrap();
        assert_eq!(group[1], members.len());
        for row in members {
            assert_eq!(row[1], group[0]);
            let link = read(&mut a, json!(["show", row[0]]));
            assert_eq!(link["source"], row[0]);
            assert_eq!(link["scope"], group[0]);
            assert_eq!(link["roots"], group[2]);
            assert_eq!(link["index_sha256"].as_str().unwrap().len(), 64);
            assert!(link["current"].is_null());
            assert!(
                paths
                    .insert(row[0].as_str().unwrap().to_owned(), group[0].clone())
                    .is_none()
            );
        }
    }
    assert_eq!(counts["modules"], paths.len());
    assert_eq!(counts["roots"], roots);
    assert_eq!(
        collect(&mut a, json!(["find", ".LEAN", 0])),
        paths
            .iter()
            .map(|(key, scope)| json!([key, scope]))
            .collect::<Vec<_>>()
    );
    let mut edges = BTreeSet::new();
    let mut reverse = BTreeSet::new();
    for (path, scope) in &paths {
        let effects = collect(&mut a, json!(["impact", path, 0]));
        assert!(effects.contains(&json!([scope])));
        for pair in collect(&mut a, json!(["edges", path, 0])) {
            let other = pair[1].as_str().unwrap();
            assert!(paths.contains_key(other));
            if pair[0] == "imports" {
                assert!(edges.insert((path.clone(), other.to_owned())));
            } else {
                assert_eq!(pair[0], "used_by");
                assert!(effects.contains(&json!([paths[other]])));
                assert!(reverse.insert((other.to_owned(), path.clone())));
            }
        }
    }
    assert_eq!(edges, reverse);
    let impact = collect(
        &mut a,
        json!(["impact", "proof/induction/price/PriceEvidence.lean", 0]),
    );
    assert!(impact.contains(&json!(["bytes"])));
    assert!(!impact.contains(&json!(["wtn"])));
    assert!(collect(&mut a, json!(["find", "Budget.lean", 0])).len() > 1);
    assert!(collect(&mut a, json!(["find", "does_not_exist", 0])).is_empty());
}

#[test]
fn no_implicit_module_selection_or_offset_coercion() {
    for q in [
        json!(["show", "Budget.lean"]),
        json!(["show", "wtn/../wtn/Chain.lean"]),
        json!(["edges", "Chain", 0]),
        json!(["impact", "", 0]),
        json!(["impact", [], 0]),
        json!(["impact", ["wtn/Chain.lean", "missing"], 0]),
        json!(["impact", [null], 0]),
        json!(["impact", vec!["wtn/Chain.lean"; 65], 0]),
        json!(["edits", "run"]),
        json!(["groups", 99999]),
        json!(["members", "WTN", 0]),
        json!(["find", "path", false]),
        json!(["find", "", 0]),
        json!(["find", "x", -1]),
        json!(["show", "wtn/Chain.lean", 0]),
        json!(["verify", "all", 0]),
        json!(["find", "x".repeat(129), 0]),
    ] {
        assert!(
            Agent::preview_task(&json!("blood_lean"), &json!([q])).is_err(),
            "{q}"
        );
    }
}

#[test]
fn product_captures_are_discoverable_without_execution() {
    let mut a = fresh();
    let rows = collect(&mut a, json!(["live", 0]));
    assert_eq!(rows.len(), wtn_zyme::blood_live::CAPTURES.len());
    for (row, item) in rows.iter().zip(wtn_zyme::blood_live::CAPTURES) {
        assert_eq!(*row, json!([item.scope, item.source]));
        let plan = read(&mut a, json!(["live", item.scope]));
        assert_eq!(plan["match"], json!(["sh", item.script, 1]));
        assert_eq!(
            plan["emit"],
            json!(["sh", "ci/blood/check.sh", "capture", item.scope, "NEW_DIR"])
        );
        for key in [item.script, item.runner, item.source, item.spec, item.audit] {
            assert_eq!(plan, read(&mut a, json!(["live", key])));
        }
        assert_eq!(
            all(
                &mut a,
                json!([
                    "guard",
                    "proof.live",
                    "checked_by",
                    item.script,
                    item.source,
                    if item.scope == "targethistory" {
                        "consumed_by"
                    } else {
                        "checked_by"
                    },
                    item.runner,
                    item.runner,
                    "checked_by",
                    item.spec
                ])
            ),
            [json!([1, 3])]
        );
        if let Some(dep) = item.requires {
            let parent = wtn_zyme::blood_live::capture(dep).unwrap();
            let groups = collect(&mut a, json!(["impact", parent.source, 0]));
            assert!(groups.contains(&json!([item.scope])));
        }
    }
    for k in [
        json!("../rewardread"),
        json!("LiveRead"),
        json!(wtn_zyme::blood_live::CAPTURES.len() + 1),
        json!(""),
        json!(null),
    ] {
        assert!(Agent::preview_task(&json!("blood_lean"), &json!([["live", k]])).is_err());
    }
}

#[test]
fn refusal_lookup_returns_the_excluded_claim_with_its_product_theorem() {
    let mut a = fresh();
    for (scope, n, last) in [("approval", 9, "globalOnce"), ("choice", 5, "wrongPoll")] {
        let item = wtn_zyme::blood_live::capture(scope).unwrap();
        let plan = read(&mut a, json!(["live", scope]));
        let page = json!(["reject", scope, 0]);
        assert_eq!(plan["reject"], page);
        let rows = collect(&mut a, page);
        assert_eq!(rows.len(), n);
        assert_eq!(rows[n - 1][0], last);
        let controls = std::fs::read_to_string(item.audit).unwrap();
        let expected: Value = serde_json::from_slice(&std::fs::read(item.spec).unwrap()).unwrap();
        for (i, r) in rows.iter().enumerate() {
            assert_eq!(expected["kernel"]["reject"][i], r[0]);
            assert!(controls.contains(&format!(
                "theorem {} : ¬ ({}) := by ",
                r[0].as_str().unwrap(),
                r[1].as_str().unwrap()
            )));
        }
        assert_eq!(rows, collect(&mut a, json!(["reject", item.audit, 0])));
    }
    for bad in [
        json!(["reject", "rewardflow", 0]),
        json!(["reject", "choice", 6]),
        json!(["reject", "approval", -1]),
    ] {
        assert!(Agent::preview_task(&json!("blood_lean"), &json!([bad])).is_err());
    }
}
