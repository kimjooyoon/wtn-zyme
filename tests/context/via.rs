use super::*;

#[test]
fn via_distinguishes_a_named_capability_from_one_explicit_graph_edge() {
    let mut a = agent();
    for key in [
        "?+snapshot_stage",
        "?+SNAPSHOT_STAGE",
        "?+wtn-zyme#snapshot_stage",
    ] {
        let out = a.tool(&json!({"q":key,"tokens":256,"remaining":2048}));
        assert_eq!(out["n"], 1);
        assert_eq!(
            out["data"][0],
            json!([1960,"snapshot_stage","available","wire",null,{"call":"find","args":[1,1960],"tokens":640,"take":2}])
        );
        let inspect = a.tool(&out["data"][0][5]);
        assert_eq!(inspect["data"][0][0], 1960);
        assert_eq!(inspect["data"][1]["argv"], json!([64, 144]));
        assert_eq!(inspect["data"][1]["dispatch"], false);
        assert_eq!(inspect["data"][1]["authority"], json!([]));
        assert!(inspect.to_string().len() < 640);
    }
    for (q, key) in [
        ("?+snapshot recovery", "snapshot_prepare"),
        ("?+how do I compile once before write", "snapshot_stage"),
        ("?+snapshot paired heap evidence", "event_stage_costs"),
        ("?+snapshot before write recovery", "snapshot_prepare"),
        ("?+wtn_commit_snapshot", "wtn_commit_snapshot"),
    ] {
        let out = a.tool(&json!({"q":q,"tokens":512,"remaining":2048}));
        assert_eq!(out["data"][0][1], key, "{out}");
        assert!(out["n"].as_u64().unwrap() <= 3);
        assert!(out.to_string().len() < 512);
    }
    for q in [
        "?snapshot grants heap",
        "?+snapshot grants heap",
        "?+snapshot grants heap heap",
    ] {
        let out = a.tool(&json!({"q":q,"tokens":512,"remaining":2048}));
        let rows = out["data"].as_array().unwrap();
        let r = rows
            .iter()
            .find(|r| r[0] == 1960)
            .unwrap_or_else(|| panic!("{out}"));
        assert_eq!(r[4], json!(["measured_by", 1961, "event_stage_costs"]));
        assert_eq!(r[5]["call"], "find");
        let edges = a.tool(&json!({"call":"find","args":["edges",r[0],r[4][0]],"remaining":2048}));
        assert!(
            edges["data"]
                .as_array()
                .unwrap()
                .contains(&json!([r[0], r[4][0], r[4][1], r[4][2]]))
        );
    }
    assert_eq!(
        a.tool(&json!({"call":"task","args":["recent"],"remaining":2048}))["n"],
        0
    );
}

#[test]
fn via_preserves_unknowns_guards_and_existing_byte_budget() {
    let mut a = agent();
    for q in [
        "?+elsewhere#snapshot_stage",
        "?+snapshot selfgrant99731",
        "?+no_such_scope_and_call",
        "?+the and",
    ] {
        assert_eq!(
            a.tool(&json!({"q":q,"tokens":256,"remaining":1024}))["data"],
            json!([[0, "unknown"]])
        );
    }
    for q in [
        "?+one two three four five six seven eight nine",
        "?+broken\nname",
        "?+",
    ] {
        let out = a.tool(&json!({"q":q,"tokens":256,"remaining":1024}));
        assert!(out["fault"].is_string(), "{out}");
    }
    for cap in [96, 128, 192, 256, 384, 512] {
        let out = a.tool(
            &json!({"q":"?+snapshot recovery","tokens":512,"remaining":cap+1024,"reserve":1024}),
        );
        assert!(out.to_string().len() < cap, "{cap} {out}");
        assert!(out["left"].as_u64().unwrap() >= 1024);
    }
    let guard=a.tool(&json!({"call":"find","args":["guard","snapshot grants heap","available"],"remaining":2048,"reserve":0}));
    assert_eq!(guard["data"][0][2], "unknown");
    let exact = a.tool(&json!({"q":"?ledger write","remaining":2048}));
    assert_eq!(exact["data"][0][1], "append");
    assert_eq!(exact["data"][0][2], "needs_bridge");
}

#[test]
fn via_separates_unverified_cross_repo_lookups_from_local_task_reuse() {
    let mut a = agent();
    for q in [
        "?+WTN demand creation",
        "?+create WTN demand",
        "?WTN demand creation",
    ] {
        let v = a.tool(&json!({"q":q,"tokens":256,"remaining":1024}));
        assert_eq!(
            v["data"][0][4],
            json!(["unverified", "wtn#publish_many", "preview"])
        );
        assert_eq!(
            v["data"][0][5],
            json!({"name":"zyme_graph","arguments":{"op":"lookup","key":"wtn#publish_many","bytes":256}})
        );
        assert!(v.to_string().len() < 256);
    }
    for (q, name) in [
        ("?+paired heap evidence", "phase_layout_costs"),
        ("?+heap allocation evidence", "heap_costs"),
        ("?+save review", "tool_match"),
        ("?+save_review", "tool_match"),
    ] {
        let v = a.tool(&json!({"q":q,"tokens":512,"remaining":1024}));
        assert_eq!(v["data"][0][1], name, "{v}");
        if name == "tool_match" {
            assert_eq!(v["data"][0][4], json!(["task", "save_review"]));
            assert_eq!(
                v["data"][0][5],
                json!({"call":"task","args":["needs","save_review"]})
            );
        }
    }
    let v = a.tool(&json!({"q":"?+create wtn zxfixture","remaining":1024,"tokens":256}));
    assert_eq!(v["data"], json!([[0, "unknown"]]));
    for (phrase, key) in [
        ("read wtn demand", "wtn#demand"),
        ("wtn feedback", "wtn#complain"),
        ("wtn reward status", "wtn#reward_status"),
    ] {
        let page = a.tool(&json!({"q":format!("?+{phrase}"),"tokens":256,"remaining":1024}));
        assert_eq!(page["data"][0][4][1], key, "{page}");
        assert_eq!(
            page["data"][0][5]["arguments"],
            json!({"op":"lookup","key":key,"bytes":256})
        );
    }
    assert_eq!(
        a.tool(&json!({"call":"task","args":["recent"],"remaining":4096}))["n"],
        0
    );
}
