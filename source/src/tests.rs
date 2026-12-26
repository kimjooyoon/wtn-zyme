use super::*;

fn add(g: &mut Graph, key: &str, body: &str) {
    let repo = key.split_once('/').unwrap().0;
    g.repos.insert(repo.into(), "a".repeat(40));
    g.files.insert(
        key.into(),
        git::File {
            text: body.into(),
            bytes: body.len(),
            id: hash(body.as_bytes()),
            lines: body.lines().count(),
        },
    );
}

pub(crate) fn workspace() -> Graph {
    let mut g = Graph::default();
    add(&mut g, "lines/src/lib.rs", "mod state;\n");
    add(&mut g, "lines/src/state.rs", "fn read() {}\n");
    add(
        &mut g,
        "lines/spec/graph.json",
        &json!({"nodes":[{"id":"doc","src":["src/state.rs#fn read("]}]}).to_string(),
    );
    add(&mut g, "wtn/src/lib.rs", "fn read() {}\n");
    add(&mut g, "wtn/tests/app.rs", "fn proof() {}\n");
    add(&mut g,"wtn/spec/graph.json",&json!({"nodes":[{"id":"app","uses":["lines/doc"],"src":["src/lib.rs#fn read("],"test":["tests/app.rs#fn proof("]}]}).to_string());
    g
}

#[test]
fn route_keeps_the_owner_and_reverse_impact_includes_its_test() {
    let mut g = workspace();
    g.connect().unwrap();
    assert!(g.data.faults.is_empty());
    let got = g
        .ask(&json!(["route", ["wtn#app", "lines/src/state.rs"]]))
        .unwrap();
    assert_eq!(
        got[3],
        json!([
            ["wtn#app", "uses", "lines#doc"],
            ["lines#doc", "src", "lines/src/state.rs"]
        ])
    );
    assert_eq!(g.ask(&json!(["where", "read"])).unwrap()[1], 2);
    let affected = g.impact(&BTreeSet::from(["lines/src/state.rs".to_owned()]));
    assert!(affected.contains(&("wtn#app".into(), "test".into(), "wtn/tests/app.rs".into())));
    assert!(affected.contains(&(
        "lines/src/lib.rs".into(),
        "mod".into(),
        "lines/src/state.rs".into()
    )));
    assert!(
        g.ask(&json!(["route", ["wtn/src/lib.rs", "lines/src/state.rs"]]))
            .is_none()
    );
}

#[test]
fn a_second_copy_of_a_symbol_cannot_cover_a_broken_anchor_or_a_deleted_peer() {
    let mut g = workspace();
    add(&mut g, "lines/src/state.rs", "fn gone(){}\n");
    g.connect().unwrap();
    assert!(
        g.data
            .faults
            .iter()
            .any(|(owner, rel, _)| owner == "lines#doc" && rel == "anchor")
    );
    let mut g = workspace();
    g.files.remove("lines/spec/graph.json");
    g.connect().unwrap();
    assert!(
        g.data
            .faults
            .contains(&("wtn#app".into(), "uses".into(), "lines#doc".into()))
    );
}

#[test]
fn a_moved_probe_names_its_old_target_and_its_candidate_separately() {
    let mut g = workspace();
    add(
        &mut g,
        "wtn/ci/hooks.json",
        &json!({"proof/f/check.sh":["src/old.rs",["read"]]}).to_string(),
    );
    add(&mut g, "wtn/proof/f/check.sh", "sh ci/hook.sh\n");
    g.connect().unwrap();
    g.obligations("wtn").unwrap();
    assert!(
        g.data
            .faults
            .iter()
            .any(|(_, rel, f)| rel == "missing:read" && f == "wtn/src/old.rs")
    );
    assert!(
        g.data
            .unresolved
            .iter()
            .any(|(_, rel, f)| rel == "candidate:read" && f == "wtn/src/lib.rs:1")
    );
}

#[test]
fn the_queue_has_no_silent_suite() {
    let mut g = Graph::default();
    add(
        &mut g,
        "p/src/checks/graph.json",
        &json!({"classes":[[1,"cargo_test",["gone"]]]}).to_string(),
    );
    add(&mut g, "p/tests/added.rs", "");
    add(&mut g, "p/ci/reads.json", "[]");
    add(&mut g, "p/ci/peers.json", "[]");
    g.connect().unwrap();
    for (a, r, b) in [
        (
            "p/tests/added.rs",
            "unregistered",
            "p/src/checks/graph.json",
        ),
        ("p/src/checks/graph.json", "queues", "p/tests/gone.rs"),
    ] {
        assert!(g.data.faults.contains(&(a.into(), r.into(), b.into())));
    }
}

#[test]
fn resume_is_query_bound_and_bytes_include_newline() {
    let mut g = workspace();
    add(
        &mut g,
        "wtn/src/lib.rs",
        &"fn read() { let _ = \"🪐\\t\"; }\n".repeat(55),
    );
    g.connect().unwrap();
    let span = json!(["wtn/src/lib.rs", 1, 55]);
    let mut result = g.ask(&json!(["slice", span, 240])).unwrap();
    let mut n = 0;
    loop {
        assert!(serde_json::to_vec(&result).unwrap().len() < 240);
        let rows = result[3].as_array().unwrap();
        assert!(!rows.is_empty());
        for row in rows {
            n += 1;
            assert_eq!(row[0], n);
        }
        let cursor = &result[2];
        if cursor.is_null() {
            break;
        }
        assert!(
            g.ask(&json!(["links", "wtn/src/lib.rs", 240, cursor]))
                .is_none()
        );
        let next = json!(["slice", span, 240, cursor]);
        result = g.ask(&next).unwrap();
        g.epoch.push('0');
        assert!(g.ask(&next).is_none());
        g.epoch.pop();
    }
    assert_eq!(n, 55);
    for v in [
        json!(["slice", ["wtn/spec/graph.json", 1, 1]]),
        json!(["slice", ["wtn/src/lib.rs", 0, 1]]),
        json!(["slice", span, 4097]),
    ] {
        assert!(g.ask(&v).is_none());
    }
}

#[test]
fn cut_preserves_nested_scope_and_relocates_only_literal_paths() {
    let text = "mod a {\n#[test]\nfn run(){\n    let _ = include_str!(\"v\");\n}\n}\n";
    let apply = |parts: Value| partition::partition("src/test.rs", "id", text, &parts);
    let frame = apply(json!([["read", 2, 5]])).unwrap();
    assert_eq!(frame[1], 1);
    assert_eq!(frame[2][0][0], "src/test/read.rs");
    assert!(frame[2][0][1].as_str().unwrap().contains("\"../v\""));
    assert_eq!(frame[2][1][1], "mod a {\ninclude!(\"test/read.rs\");\n}\n");
    for bad in [
        json!([["bad", 3, 5]]),
        json!([["bad", 2, 4]]),
        json!([["../", 2, 5]]),
        json!([["a", 2, 5], ["b", 3, 4]]),
    ] {
        assert!(apply(bad).is_err());
    }
}
