use serde_json::{Value, json};
use wtn_zyme::Agent;
#[path = "capabilities/bundle.rs"]
mod bundle;
#[path = "capabilities/checkpoint.rs"]
mod checkpoint;

fn fresh() -> Agent {
    Agent::open(None).unwrap()
}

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

fn all(a: &mut Agent, args: Value) -> Vec<Value> {
    let mut q = json!({"call":"find","args":args});
    let mut out = vec![];
    loop {
        q["remaining"] = json!(16384);
        q["tokens"] = json!(512);
        let page = a.tool(&q);
        assert!(page["fault"].is_null(), "{page} {q}");
        out.extend_from_slice(page["data"].as_array().unwrap());
        if page["next"].is_null() {
            assert_eq!(page["n"], out.len());
            return out;
        }
        assert_eq!(page["next"]["from"], out.len());
        q = page["next"].clone()
    }
}

#[test]
fn discover_verify_and_replay_stream() {
    let mut a = fresh();
    let hits = all(&mut a, json!(["search", "sparse balance"]));
    assert_eq!(hits[0][1], "compact_index");
    let index = all(&mut a, json!(["show", hits[0][0]]));
    let spec: Value = serde_json::from_str(include_str!("../streams/protocol.json")).unwrap();
    let scope: Value = serde_json::from_str(include_str!("../proof/ledger/scope.json")).unwrap();
    let layout = &spec["constraints"]["7"];
    let sparse = &scope["kernel"]["sparse"];
    for field in ["key", "mask", "tail", "inline"] {
        assert_eq!(index[1]["sparse"][field], layout["sparse"][field]);
    }
    assert_eq!(index[1]["sparse"]["width"], layout["width"]);
    for field in ["tail", "inline"] {
        assert_eq!(layout["sparse"][field], sparse[field]);
    }
    assert_eq!(layout["sparse"]["packed"], sparse["lanes"]);
    let lean = include_str!("../proof/ledger/Check.lean");
    for name in sparse["proofs"].as_array().unwrap() {
        let name = name.as_str().unwrap();
        assert!(lean.contains(&format!("``Book.Sparse.{name},")));
    }
    for name in layout["sparse"]["proofs"].as_array().unwrap() {
        assert!(lean.contains(&format!("``{},", name.as_str().unwrap())));
    }
    let tune = all(&mut a, json!(["show", "tune_stream"]));
    let frame = &tune[1]["example"];
    assert_eq!(frame[2], index[1]["example"][2]);
    let receipts = a.request(&index[1]["example"]).unwrap();
    for objective in 0..3 {
        let mut request = frame.clone();
        request[3] = json!(objective);
        let t = a.request(&request).unwrap();
        assert_eq!(t[4][4], json!([]));
        assert!(t[4][3].as_array().unwrap().iter().any(|r| r[0] == 7));
        let v = a
            .request(&json!([tune[1]["replay"][0], t[1], t[2], t[3], frame[2]]))
            .unwrap();
        assert_eq!(v[3], 3);
        for i in 0..3 {
            assert_eq!(v[5][i][2], receipts[1][i]);
        }
    }
    let checks = all(&mut a, json!(["why", hits[0][0]]));
    for path in [
        "proof/ledger/check.sh",
        "proof/ledger/Sparse.lean",
        "src/book/index/sparse.rs",
    ] {
        assert!(checks.iter().any(|v| v[3] == path));
    }
}

#[test]
fn registry_matches_live_calls_events_and_ports() {
    let mut a = fresh();
    let mut names = vec![];
    let mut page = a.tool(&json!({"tokens":4096,"take":64}));
    assert_eq!(page["data"], json!(["find"]));
    page = a.tool(&json!({"q":"*","tokens":4096,"take":64}));
    names.extend_from_slice(page["data"].as_array().unwrap());
    let jobs = all(&mut a, json!(["list", "call"]));
    assert_eq!(jobs.iter().map(|r| r[1].clone()).collect::<Vec<_>>(), names);
    for name in names {
        assert_eq!(all(&mut a, json!(["show", name]))[1], json!({"q":name}));
        let d = a.tool(&json!({"q":name,"remaining":4096,"tokens":2048}));
        let row = &d["data"][0];
        assert!(
            row["example"]["call"] == name || row["call"] == name && row["requires"].is_string(),
            "{d}"
        )
    }
    let schema = a.request(&json!([10])).unwrap();
    let ops = all(&mut a, json!([4, "op"]));
    assert_eq!(ops.len(), schema[1].as_array().unwrap().len());
    for (node, ports) in ops.iter().zip(schema[1].as_array().unwrap()) {
        let d = &all(&mut a, json!([1, node[0]]))[1];
        assert_eq!(json!([d["op"], d["in"], d["out"], d["bits"]]), *ports);
        let rows = all(&mut a, json!([2, node[0]]));
        for ty in ports[1].as_array().unwrap() {
            assert!(
                rows.iter()
                    .any(|r| r[1] == "input" && r[2] == 400 + ty.as_u64().unwrap())
            )
        }
        assert!(
            rows.iter()
                .any(|r| r[1] == "output" && r[2] == 400 + ports[2].as_u64().unwrap())
        )
    }
    page = a.tool(&json!({"call":"events","tokens":4096,"remaining":4096}));
    let events = all(&mut a, json!([4, "event"]));
    assert_eq!(page["n"], events.len());
    for (i, event) in events.iter().enumerate() {
        let detail = all(&mut a, json!([1, event[0]]));
        assert_eq!(detail[1]["event"], i);
        assert_eq!(page["data"][i], event[1])
    }
    for check in all(&mut a, json!([4, "check"])) {
        let k = check[1].as_str().unwrap();
        assert!(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join(k)
                .is_file(),
            "{k}"
        );
    }
}

#[test]
fn direction_exclusions_and_unknowns_are_distinct() {
    let mut a = fresh();
    let d = all(&mut a, json!([6]));
    assert_eq!(d[0][1], "zyme");
    let goals = all(&mut a, json!(["list", "goal"]));
    for target in goals {
        assert!(d.contains(&json!([1, "targets", target[0], target[1]])));
        assert_eq!(target[2], "goal")
    }
    for n in all(&mut a, json!([4, "*", "excluded"])) {
        let reason = all(&mut a, json!(["why", n[0]]));
        for rel in ["because", "alternative", "checked_by"] {
            assert!(reason.iter().any(|r| r[1] == rel), "{reason:?}")
        }
    }
    for s in ["comments", "annotations", "COMMENT"] {
        let q = a.tool(&json!({"q":format!("??{s}"),"remaining":4096}));
        assert_eq!(q["data"][0][2], "excluded", "{q}");
        assert_eq!(q["data"][1][3], "unchecked_text_drift");
    }
    let writes = a.tool(&json!({"q":"?ledger write","remaining":4096}));
    assert_eq!(writes["data"][0][1], "append");
    assert_eq!(writes["data"][0][2], "needs_bridge");
    for arg in [
        json!(["?synthesizer_abc_987654"]),
        json!([3, 9999]),
        json!(["why", "does_not_exist"]),
    ] {
        assert_eq!(all(&mut a, arg), vec![json!([0, "unknown"])])
    }
    assert_eq!(
        all(&mut a, json!(["why", "ledger write"])),
        all(&mut a, json!(["ledger write"]))
    );
    assert_eq!(all(&mut a, json!(["signed_append"]))[0][2], "external");
}

#[test]
fn rss_limit_is_a_linkable_program_with_an_exact_integer_boundary() {
    let mut a = fresh();
    let show = all(&mut a, json!(["show", "rss_floor"]));
    let link = &show[1]["link"];
    assert_eq!(link[0], 19);
    let code = &a.request(link).unwrap()[1];
    for page in [4096u64, 16384, 65536] {
        for factor in [1u64, 1000, u64::MAX] {
            let limit = page.saturating_mul(factor);
            for base in [page, limit - 1, limit, limit.saturating_add(1), u64::MAX] {
                let trace = a
                    .request(&json!([34, code, [base, page, factor], []]))
                    .unwrap();
                assert_eq!(
                    trace[3],
                    json!([
                        1,
                        [
                            [0, base / factor],
                            [0, base / page],
                            [5, u128::from(base) >= u128::from(page) * u128::from(factor)]
                        ]
                    ])
                );
            }
        }
    }
    for input in [[1, 0, 1000], [1, 4096, 0]] {
        let result = a.request(&json!([34, code, input, []]));
        assert!(result.is_err() || result.unwrap()[3][0] != 1);
    }
}

#[test]
fn matched_routes_require_a_host_and_link_to_the_same_schema() {
    let mut a = fresh();
    let schema: Value = serde_json::from_str(include_str!("../bridge/protocol.json")).unwrap();
    for (key, mode, op) in [
        ("wtn_add", 72, 3),
        ("wtn_snapshot", 73, 0),
        ("wtn_add_native", 70, 3),
        ("wtn_snapshot_native", 71, 0),
    ] {
        let res = all(&mut a, json!(["show", key]));
        assert_eq!(res[0][2], "needs_bridge");
        assert_eq!(res[1]["bridge"], mode);
        assert_eq!(res[1]["mode"], op);
        assert!(schema["argv"].as_array().unwrap().contains(&res[1]["argv"]));
        let path = res[1]["schema"]
            .as_str()
            .unwrap()
            .strip_prefix("bridge/protocol.json#")
            .unwrap();
        assert_eq!(
            schema.pointer(path).unwrap()["modes"][mode.to_string()][0],
            op
        );
        assert_eq!(
            all(
                &mut a,
                json!([
                    "guard",
                    "matched_output",
                    "uses",
                    key,
                    key,
                    "requires",
                    "host_authority",
                    key,
                    "checked_by",
                    "bridge/check.sh"
                ])
            ),
            vec![json!([1, 3])]
        );
    }
}

#[test]
fn contracts_check_exact_keys_and_return_only_the_first_obstacle() {
    let mut a = fresh();
    let obligations = json!([
        8,
        ["zyme", "prioritizes", "exact_ledger"],
        ["zyme", "prioritizes", "agent_only"],
        ["zyme", "prioritizes", "bounded_context"],
        ["zyme", "targets", "os"],
        ["comments", "excluded"],
        ["comments", "because", "typed_dag"],
        ["comments", "alternative", "graph"],
        ["implicit_write", "excluded"],
        ["append", "requires", "host_authority"],
        ["append", "requires", "verify_before_commit"],
        ["lossy_money", "excluded"],
        ["runtime_lean", "excluded"],
        ["runtime_python", "excluded"],
        ["human_ui", "excluded"],
        ["speed_1000x", "goal"],
        ["memory_1000x", "goal"]
    ]);
    assert_eq!(all(&mut a, obligations), vec![json!([1, 16])]);
    let mismatch = all(
        &mut a,
        json!([
            "guard",
            ["compile", "available"],
            ["append", "available"],
            ["os", "available"]
        ]),
    );
    assert_eq!(mismatch[0], json!([0, 1, "mismatch"]));
    assert_eq!(mismatch[1][1], "append");
    assert_eq!(a.tool(&mismatch[2])["data"][1][3], "host_authority");
    for name in ["comment", "ghost", "??compile"] {
        assert_eq!(
            all(&mut a, json!([8, [name, "excluded"]]))[0],
            json!([0, 0, "unknown", 0])
        )
    }
    assert_eq!(
        all(&mut a, json!([8, ["append", "uses", 4567]]))[0],
        json!([0, 0, "unknown", 2])
    );
    assert_eq!(
        all(&mut a, json!([8, ["compile", "uses", "comments"]]))[0],
        json!([0, 0, "mismatch"])
    );
    assert_eq!(
        all(&mut a, json!([8, [20, "because", 4]]))[0],
        json!([1, 1])
    );
}
include!("capabilities/award.rs");
include!("capabilities/wire.rs");
include!("capabilities/program.rs");
include!("capabilities/cycle.rs");
include!("capabilities/scatter.rs");
include!("capabilities/phase.rs");
include!("capabilities/fused.rs");
include!("capabilities/period.rs");
include!("capabilities/retained.rs");
include!("capabilities/trial.rs");
include!("capabilities/recovery.rs");
include!("capabilities/reconnect.rs");
include!("capabilities/flights.rs");
include!("capabilities/grants.rs");
include!("capabilities/resume.rs");
include!("capabilities/octets.rs");
include!("capabilities/recheck.rs");
include!("capabilities/usage.rs");
include!("capabilities/payouts.rs");
#[path = "capabilities/bind.rs"]
mod bind;
#[path = "capabilities/program_scope.rs"]
mod program_scope;
#[path = "capabilities/reuse.rs"]
mod reuse;
include!("capabilities/crash.rs");
include!("capabilities/findex.rs");
include!("capabilities/fdelta.rs");
include!("capabilities/dindex.rs");
include!("capabilities/isolate.rs");
include!("capabilities/epochs.rs");
#[path = "capabilities/checked.rs"]
mod checked;
#[path = "capabilities/columns.rs"]
mod columns;
#[path = "capabilities/indexed.rs"]
mod indexed;
#[path = "capabilities/position_join.rs"]
mod position_join;
#[path = "capabilities/retained_page.rs"]
mod retained_page;
include!("capabilities/spans.rs");
include!("capabilities/proofplan.rs");
include!("capabilities/refine.rs");
include!("capabilities/gatereview.rs");
include!("capabilities/fair.rs");
include!("capabilities/casplan.rs");
include!("capabilities/coalesce.rs");
include!("capabilities/fundguard.rs");
include!("capabilities/payers.rs");
include!("capabilities/settle.rs");
include!("capabilities/covplan.rs");
