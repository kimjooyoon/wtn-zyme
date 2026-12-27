#[test]
fn program_commit_resolves_the_isolated_host_and_replay_within_default_pages() {
    let mut a = fresh();
    let bridge: Value = serde_json::from_str(include_str!("../../bridge/protocol.json")).unwrap();
    let perf: Value = serde_json::from_str(include_str!("../../perf/protocol.json")).unwrap();
    let show = |a: &mut Agent, id: Value| {
        let page = a.tool(&json!({"call":"find","args":["show",id],"remaining":8192}));
        assert!(page["next"].is_null(), "{page}");
        assert_eq!(page["data"][1]["dispatch"], false);
        assert_eq!(page["data"][1]["retry"], false);
        page["data"][1].clone()
    };
    let p = show(&mut a, json!("program_commit"));
    let host = show(&mut a, p["host"].clone());
    let route = show(&mut a, p["cost"].clone());
    let schema = &bridge["matched"]["program"];
    assert_eq!(host["bin"], schema["bin"][0]);
    assert_eq!(host["bridge"], p["in"][1]);
    assert_eq!(p["max_B"], schema["max_stdin"]);
    assert!(bridge["argv"].as_array().unwrap().contains(&host["argv"]));
    assert_eq!(route["in"], perf["program"]["input"]);
    assert_eq!(route["scores"], perf["program"]["score"]);
    assert_eq!(route["work"], perf["program"]["work"]);
    assert_eq!(
        all(
            &mut a,
            json!([
                "guard",
                "plan_commit",
                "uses",
                "program_commit",
                "program_commit",
                "measured_by",
                "program_route",
                "wtn_program",
                "requires",
                "host_authority"
            ])
        ),
        vec![json!([1, 3])]
    );
}

#[test]
fn commit_view_links_both_host_grants_to_the_exact_trial_and_proof() {
    let mut a = fresh();
    for id in [
        533, 538, 563, 564, 565, 567, 568, 572, 575, 577, 578, 579, 582, 583,
    ] {
        let page = a.tool(&json!({"call":"find","args":["show",id],"remaining": 16384}));
        assert!(page["next"].is_null(), "{page}");
        assert_eq!(page["data"][0][0], id);
        assert_eq!(page["data"][1]["dispatch"], false);
    }
    let v = all(&mut a, json!(["show", "commit_view"]));
    let schema: Value = serde_json::from_str(include_str!("../../bridge/protocol.json")).unwrap();
    let perf: Value = serde_json::from_str(include_str!("../../perf/protocol.json")).unwrap();
    let scope: Value = serde_json::from_str(include_str!("../../proof/ledger/scope.json")).unwrap();
    assert_eq!(v[0][0], 533);
    assert_eq!(v[1]["op"], schema["matched"]["view"]["op"]);
    let planner = all(&mut a, json!(["show", v[1]["plan"]]));
    assert_eq!(planner[0][1], "plan_reads");
    let rule = all(&mut a, json!(["show", planner[1]["check"]]));
    let proof = &scope["kernel"]["commit_view"];
    let writes = all(&mut a, json!(["show", "plan_writes"]));
    assert_eq!(
        writes[1]["in"].as_array().unwrap()[..2],
        proof["series"]["op"].as_array().unwrap()[..]
    );
    let costs = all(&mut a, json!(["show", writes[1]["cost"]]));
    assert_eq!(costs[1]["in"], perf["series"]["input"]);
    assert_eq!(costs[0][0], perf["series"]["id"]);
    assert_eq!(rule[0][1], "read_overlap");
    assert!(
        proof["proofs"]
            .as_array()
            .unwrap()
            .contains(&rule[1]["proof"])
    );
    assert_eq!(
        rule[1]["evidence"],
        "proof/ledger/scope.json#/kernel/commit_view/overlap"
    );
    let sample = a.request(&rule[1]["in"]).unwrap();
    assert_eq!(sample[2][2], proof["overlap"]["queries"][2]);
    for key in ["plan", "queries"] {
        assert_eq!(planner[1][key], schema["matched"]["view"][key]);
    }
    let binding = all(&mut a, json!(["show", v[1]["out"]]));
    assert_eq!(binding[1]["dispatch"], false);
    assert_eq!(binding[1]["retry"], false);
    assert_eq!(v[1]["dispatch"], false);
    let nav = all(&mut a, json!(["show", v[1]["route"]]));
    assert_eq!(nav[0][1], "view_route");
    assert_eq!(nav[1]["local"], json!([62, 10, "7.json", "8.json"]));
    assert_eq!(nav[1]["dispatch"], false);
    assert_eq!(nav[1]["retry"], false);
    assert_eq!(
        nav[1]["record"],
        json!(["sh", "ci/record.sh", "run_id", "view"])
    );
    let costs = all(&mut a, json!(["show", nav[1]["costs"]]));
    let bin = all(&mut a, json!(["show", costs[1]["bin"]]));
    let spec = &perf["view_bin"];
    assert_eq!(bin[0][0], spec["id"]);
    assert_eq!(bin[1]["bin"], schema["matched"]["view"]["bin"][0]);
    assert_eq!(bin[1]["work"], spec["work"]);
    assert_eq!(bin[1]["in"], spec["input"]);
    assert_eq!(bin[1]["scores"], spec["score"]);
    assert_eq!(bin[1]["retry"], false);
    assert!(a.request(&json!([62, 10, {}, {}, 3])).is_err());
    let prior = all(&mut a, json!(["show", nav[1]["append"]]));
    let case = &perf["append"];
    assert_eq!(prior[0][0], case["id"]);
    assert_eq!(prior[1]["in"], case["input"]);
    assert_eq!(prior[1]["work"], case["work"]);
    assert_eq!(prior[1]["source"], case["source"]);
    let lemma = all(&mut a, json!(["show", prior[1]["proof"]]));
    assert_eq!(lemma[0][1], "proof/ledger/Matched.lean");
    assert_eq!(case["rule"], schema["matched"]["add"]["funded"]);
    assert_eq!(prior[1]["retry"], false);
    assert_eq!(prior[1]["scores"], case["score"]);
    assert_eq!(
        scope["kernel"]["matched"]["funded"]["modes"],
        json!([72, 76])
    );
    assert!(a.request(&json!([62, 10, {}, {}, 2])).is_err());
    assert!(a.request(&json!([62, 10, {}, {}])).is_err());
    assert_eq!(v[1]["evidence"][0], perf["commit_view"]["source"]);
    assert_eq!(v[1]["evidence"][2], perf["commit_view"]["work"]);
    assert_eq!(v[1]["modes"], perf["commit_view"]["modes"]);
    for (i, key) in ["wtn_commit_view_native", "wtn_commit_view"]
        .into_iter()
        .enumerate()
    {
        let d = all(&mut a, json!(["show", key]));
        assert_eq!(d[0][2], "needs_bridge");
        assert_eq!(d[1]["bridge"], v[1]["modes"][i]);
        assert_eq!(d[1]["retry"], false);
        assert!(schema["argv"].as_array().unwrap().contains(&d[1]["argv"]));
        assert_eq!(
            all(
                &mut a,
                json!([
                    "guard",
                    "commit_view",
                    "uses",
                    key,
                    key,
                    "requires",
                    "host_authority",
                    key,
                    "checked_by",
                    "examples/evidence/joined.rs"
                ])
            ),
            vec![json!([1, 3])]
        );
    }
    for p in scope["kernel"]["commit_view"]["proofs"].as_array().unwrap() {
        assert!(
            include_str!("../../proof/ledger/Check.lean")
                .contains(&format!("``{},", p.as_str().unwrap()))
        );
    }
}

#[test]
fn quote_plan_exposes_the_read_boundary_and_checked_route() {
    let mut a=fresh();
    let plan=all(&mut a,json!(["show","quote_slots"]));
    assert_eq!(plan[1]["wire"],json!([65,3]));
    let route=all(&mut a,json!(["show",plan[1]["next"]]));
    assert_eq!(route[1]["wire"],json!([67,3]));
    let host=all(&mut a,json!(["show",plan[1]["host"]]));
    let series=all(&mut a,json!(["show",host[1]["series"]]));
    let trace=all(&mut a,json!(["show",series[1]["next"]]));
    let path=all(&mut a,json!(["show",trace[1]["page"]]));
    assert_eq!(series[1]["wire"],json!([65,4]));
    assert_eq!(trace[1]["wire"],json!([65,5]));
    assert_eq!(path[1]["task"],"quote_path");
    for spec in [&plan[1],&route[1],&host[1],&series[1],&trace[1],&path[1]] {
        assert_eq!(spec["retry"],false);
        assert_eq!(spec["dispatch"],false);
        assert!(spec.to_string().len()<=384);
    }
    assert_eq!(all(&mut a,json!([
        "guard","quote_slots","checked_by","proof/ledger/Quotes.lean",
        "quote_route","requires","quote_host",
        "quote_host","excludes","implicit_write"
    ])),vec![json!([1,3])]);
    let s:Value=serde_json::from_str(include_str!("../../proof/ledger/scope.json")).unwrap();
    for p in s["kernel"]["quotes"]["proofs"].as_array().unwrap(){
        assert!(include_str!("../../proof/ledger/Check.lean").contains(&format!("``{},",p.as_str().unwrap())));
    }
}

#[test]
fn input_review_links_the_probe_contract_and_authority_before_execution() {
    let mut a = fresh();
    let spec = all(&mut a, json!(["show","input_review"]));
    assert_eq!(spec[0][0],643);
    assert_eq!(spec[1]["wire"],json!([66,2]));
    let output=all(&mut a,json!(["show",spec[1]["out"]]));
    assert_eq!(output[0][0],644);
    for result in [&spec[1],&output[1]] {
        assert_eq!(result["retry"],false);
        assert_eq!(result["dispatch"],false);
        assert!(result.to_string().len()<=384);
    }
    assert_eq!(all(&mut a,json!([
        "guard","input_review","requires","host_authority",
        "input_review","checked_by","proof/ledger/Delivery.lean",
        "input_plan","excludes","implicit_write"
    ])),vec![json!([1,3])]);
}

#[test]
fn selected_supply_is_bounded_and_links_to_the_ordered_proof() {
    let mut a = fresh();
    let spec = all(&mut a, json!(["show", "selected_supply"]));
    assert_eq!(spec[0][0], 637);
    assert_eq!(spec[1]["wire"], json!([65, 2]));
    assert_eq!(spec[1]["schema"], 541);
    assert_eq!(spec[1]["bound_input_output_or_unknown"], json!({"scope":[0,0],"stop":64}));
    let output = all(&mut a, json!(["show", spec[1]["out"]]));
    assert_eq!(output[0][0], 638);
    for result in [&spec[1], &output[1]] {
        assert_eq!(result["retry"], false);
        assert_eq!(result["dispatch"], false);
        assert!(result.to_string().len() <= 384);
    }
    assert_eq!(
        all(&mut a, json!([
            "guard", "selected_supply", "requires", "supply_review",
            "selected_supply", "checked_by", "proof/ledger/Supply.lean",
            "selected_order", "excludes", "implicit_write"
        ])),
        vec![json!([1, 3])]
    );
}

#[test]
fn supply_review_connects_only_to_evidence_and_read_only_decisions() {
    let mut a = fresh();
    let spec = all(&mut a, json!(["show", "supply_review"]));
    assert_eq!(spec[0][0], 541);
    assert_eq!(spec[1]["job"], json!([65]));
    let decision = all(&mut a, json!(["show", spec[1]["out"]]));
    assert_eq!(decision[1]["dispatch"], false);
    assert_eq!(decision[1]["retry"], false);
    assert_eq!(decision[1]["faults"][4][0], 16);
    assert_eq!(
        all(
            &mut a,
            json!([
                "guard",
                "task_graph",
                "offers",
                "supply_review",
                "supply_review",
                "excludes",
                "retry_uncertain_write",
                "supply_review",
                "checked_by",
                "proof/ledger/Supply.lean"
            ])
        ),
        vec![json!([1, 3])]
    );
    let s: Value = serde_json::from_str(include_str!("../../proof/ledger/scope.json")).unwrap();
    for p in s["kernel"]["supply"]["proofs"].as_array().unwrap() {
        assert!(
            include_str!("../../proof/ledger/Check.lean")
                .contains(&format!("``{},", p.as_str().unwrap()))
        );
    }
}

#[test]
fn delivery_checks_have_no_consumption_or_payment_effect() {
    let mut a = fresh();
    let d = all(&mut a, json!(["show", "delivery_check"]));
    assert_eq!(d[1]["op"], 66);
    assert_eq!(d[1]["states"][3], "withheld");
    for key in ["dispatch", "retry", "consumed"] {
        assert_eq!(d[1][key], false);
    }
    assert_eq!(
        all(
            &mut a,
            json!([
                "guard",
                "task_graph",
                "offers",
                "delivery_check",
                "delivery_check",
                "checked_by",
                "proof/ledger/Delivery.lean"
            ])
        ),
        vec![json!([1, 2])]
    );
}

#[test]
fn delivery_stream_links_a_host_pin_to_a_checked_prefix() {
    let mut a = fresh();
    let spec = all(&mut a, json!(["show", "delivery_stream"]));
    assert_eq!(spec[1]["op"], 69);
    let input = all(&mut a, json!(["show", spec[1]["profile"]]));
    assert_eq!(input[1]["task"], "delivery_profile");
    let out = all(&mut a, json!(["show", spec[1]["out"]]));
    assert_eq!(out[1]["consumed"], false);
    assert_eq!(out[1]["retry"], false);
    assert_eq!(
        all(
            &mut a,
            json!([
                "guard",
                "delivery_stream",
                "requires",
                "delivery_profile",
                "delivery_cursor",
                "checked_by",
                "proof/ledger/Delivery.lean",
                "delivery_stream",
                "excludes",
                "implicit_write"
            ])
        ),
        vec![json!([1, 3])]
    );
    let s: Value = serde_json::from_str(include_str!("../../proof/ledger/scope.json")).unwrap();
    for p in s["kernel"]["delivery"]["proofs"].as_array().unwrap() {
        assert!(
            include_str!("../../proof/ledger/Check.lean")
                .contains(&format!("``{},", p.as_str().unwrap()))
        );
    }
}

#[test]
fn page_folding_links_to_an_explicit_read_only_contract() {
    let mut a = fresh();
    let v = all(&mut a, json!(["show", "wtn_snapshot_fold"]));
    let f = &v[1];
    assert_eq!(v[0][2], "needs_bridge");
    assert_eq!(f["argv"], json!([75, "dir"]));
    assert_eq!(f["mode"], 0);
    assert_eq!(f["dispatch"], false);
    assert_eq!(f["retry"], false);
    let checks: Value = serde_json::from_str(include_str!("../../src/checks/graph.json")).unwrap();
    assert_eq!(f["compare"], checks["fold"]["wire"]);
    assert_eq!(
        all(
            &mut a,
            json!([
                "guard",
                "wtn_snapshot_fold",
                "requires",
                "host_authority",
                "wtn_snapshot_fold",
                "checked_by",
                "proof/ledger/fold.smt2",
                "wtn_snapshot_fold",
                "measured_by",
                "view_costs"
            ])
        ),
        vec![json!([1, 3])]
    );
}
