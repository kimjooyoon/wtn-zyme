use super::*;

#[test]
fn integration_tests_fit_the_source_limit_even_when_the_push_skips_their_edit() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../tests");
    let mut pending = vec![root.clone()];
    let mut checked = false;
    while let Some(dir) = pending.pop() {
        for item in std::fs::read_dir(dir).unwrap() {
            let item = item.unwrap();
            let path = item.path();
            let kind = item.file_type().unwrap();
            if kind.is_dir() {
                pending.push(path);
            } else if path.extension().is_some_and(|ext| ext == "rs") {
                assert!(kind.is_file(), "{}", path.display());
                let n = std::fs::read_to_string(&path).unwrap().lines().count();
                assert!(n <= LIMIT, "{} {n}/{LIMIT}", path.display());
                checked |= path == root.join("capabilities.rs");
            }
        }
    }
    assert!(checked);
}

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
fn projected_cases_use_the_first_literal_and_survive_a_bounded_query() {
    let mut g = workspace();
    let path = "wtn/spec/local-attacks.txt";
    let target = "wtn/src/data.txt";
    add(&mut g, target, "one\n  two\nthree\n  two\nthree\n");
    add(
        &mut g,
        path,
        "attack src/data.txt: both\n-   two\n- three\n+ new\nattack src/data.txt: more\n+ extra\nattack src/data.txt: one\n- one\n+ four\n",
    );
    g.connect().unwrap();
    assert!(g.data.faults.is_empty());
    let id = format!("{path}#1");
    assert_eq!(
        g.ask(&json!(["cases", [target, 3], 160])).unwrap()[3],
        json!([[id, "edits_first", [2, 3]]])
    );
    assert_eq!(g.ask(&json!(["cases", [target, 4]])).unwrap()[1], 0);
    let page = g.ask(&json!(["cases", [target], 160])).unwrap();
    assert_eq!(page[1], 3);
    assert!(page[2].is_array());
    assert_eq!(
        g.ask(&json!(["cases", [target], 160, page[2]])).unwrap()[3][0][1],
        "appends"
    );
    assert!(
        g.ask(&json!(["cases", [target, 2], 160, page[2]]))
            .is_none()
    );
    for at in [0, 6] {
        assert!(g.ask(&json!(["cases", [target, at]])).is_none());
    }
    assert_eq!(
        g.ask(&json!(["where", id])).unwrap()[3],
        json!([[path, 1, 4], [target, 2, 3]])
    );
    assert!(
        g.impact(&BTreeSet::from([target.into()]))
            .contains(&(path.into(), "case".into(), id))
    );
}

#[test]
fn stale_and_invalid_cases_cannot_borrow_a_match_from_a_different_file() {
    let mut g = workspace();
    let path = "wtn/spec/chain-attacks.txt";
    add(
        &mut g,
        path,
        "attack src/lib.rs: gone\n- proof\n+ new\nattack ../lines/src/lib.rs: escape\n+ extra\nattack src/lib.rs: same\n- read\n+ read\n",
    );
    g.connect().unwrap();
    for (i, why) in [
        (1, "stale_target"),
        (4, "missing_target"),
        (6, "unchanged_target"),
    ] {
        assert!(
            g.data
                .faults
                .iter()
                .any(|(key, rel, _)| key == &format!("{path}#{i}") && rel == why)
        );
    }
    assert_eq!(g.data.faults.len(), 3);
    assert!(g.ask(&json!(["cases", ["wtn/src/lib.rs"]])).is_none());
}

#[test]
fn absent_metadata_is_not_an_empty_result() {
    let mut g = workspace();
    let source = "wtn/spec/attacks.txt";
    add(&mut g, source, "attack src/lib.rs: edge\n- {}\n-\n+ { }\n");
    g.connect().unwrap();
    let q = json!(["cases", ["wtn/src/lib.rs", 1]]);
    assert_eq!(g.ask(&q).unwrap()[3][0][2], json!([1, 1]));
    g.data.edges.retain(|(src, _, _)| !src.starts_with(source));
    assert!(g.ask(&q).is_none());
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
fn routing_is_reachable_from_workflows_and_a_missing_driver_blocks_the_graph() {
    let mut g = Graph::default();
    for (file, body) in [
        (
            "p/src/checks/graph.json",
            json!({"classes":[[1,"cargo_test",[]]]}),
        ),
        ("p/ci/reads.json", json!([])),
        ("p/ci/peers.json", json!([])),
        (
            "p/ci/cost.json",
            json!({"routing":{"auto":{"selector":["ci/route.sh","ci/route/main.rs"]}}}),
        ),
    ] {
        add(&mut g, file, &body.to_string());
    }
    add(&mut g, "p/ci/route/main.rs", "fn main() {}");
    add(&mut g, "p/ci/route_test.sh", "");
    let flow = "p/.github/workflows/2.yml";
    add(&mut g, flow, "sh ci/route.sh");
    g.connect().unwrap();
    let edge = (flow.into(), "host_selector".into(), "p/ci/route.sh".into());
    assert!(g.data.edges.contains(&edge));
    assert!(g.data.faults.contains(&edge));
}

#[test]
fn a_stale_read_guard_must_be_compiled_and_link_to_its_test() {
    let mut g = Graph::default();
    let src = "p/src/author/store/inputs.rs";
    let test = "p/tests/checks/author.rs";
    add(&mut g, src, "");
    add(
        &mut g,
        "p/src/checks/graph.json",
        &json!({"classes":[[1,"cargo_test",[]]]}).to_string(),
    );
    add(&mut g, "p/ci/reads.json", "[]");
    add(&mut g, "p/ci/peers.json", "[]");
    g.connect().unwrap();
    for (a, r, b) in [
        (src, "checked_by", test),
        ("p/ci/queue.sh", "executes", src),
        ("p/ci/trial-bundle.sh", "executes", src),
        ("p/ci/trial-reads.json", "checked_by", src),
        ("p/ci/author.sh", "executes", src),
    ] {
        let edge = (a.into(), r.into(), b.into());
        assert!(g.data.edges.contains(&edge));
        assert!(g.data.faults.contains(&edge));
    }
    assert!(g.data.faults.contains(&(
        "p/ci/reads.json".into(),
        "missing:compiles".into(),
        src.into()
    )));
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
