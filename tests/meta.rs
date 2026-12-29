use serde_json::{Value, json};
use wtn_zyme::Agent;

include!("meta/place.rs");
include!("meta/phases.rs");
include!("meta/references.rs");
include!("meta/push_range.rs");
include!("meta/claim_build.rs");
include!("meta/runner.rs");

#[test]
fn workflows_are_compiled() {
    let mut a = Agent::open(None).unwrap();
    let job = serde_json::from_str::<Value>(include_str!("../ci/0.json")).unwrap();
    let src = &a.request(&json!([19, job])).unwrap()[1];
    let full = a.request(&json!([30, src, [1, 25]])).unwrap();
    let quick = a.request(&json!([30, src, [0, 99]])).unwrap();
    assert_eq!(
        full[2],
        "8a9cb6ae49768cdea4c1b974f4b906165e8711f823633fc8b63b1ba5fb81ea98"
    );
    assert_ne!(full[2], quick[2]);
    assert_eq!(quick[1][0][2], 45);
    assert_eq!(quick[1][2][1], json!([0]));
    assert_eq!(full[1][2][1], json!([]));
    assert_eq!(
        full[1][2][3],
        json!([
            0, 1, 24, 25, 26, 27, 29, 2, 18, 3, 10, 11, 12, 15, 19, 21, 22, 16, 17, 31, 28, 13
        ])
    );
    assert_eq!(
        full[1][1][3],
        json!([0, 1, 24, 8, 3, 9, 14, 20, 23, 30, 28, 13])
    );
    let jobs = &full[3]["jobs"];
    assert_eq!(jobs.as_object().unwrap().len(), 7);
    assert_eq!(jobs["host"]["runs-on"], "ubuntu-24.04-arm");
    assert_eq!(
        jobs["host"]["permissions"],
        json!({"contents":"read","actions":"read"})
    );
    assert_eq!(
        full[3]["on"]["workflow_dispatch"]["inputs"]["runner"]["options"],
        json!(["auto", "macos-15", "ubuntu-24.04-arm"])
    );
    assert_eq!(quick[3]["jobs"]["z2"]["needs"], json!(["host", "z0"]));
    for i in 0..3 {
        let z = &jobs[format!("z{i}")];
        let l = &jobs[format!("l{i}")];
        assert_eq!(z["needs"], json!(["host"]));
        assert_eq!(
            z["runs-on"],
            "${{ needs.host.outputs.runner == 'macos-15' && 'macos-15' || 'ubuntu-24.04-arm' }}"
        );
        assert_eq!(l["runs-on"], "ubuntu-24.04-arm");
        assert_eq!(l["needs"], json!(["host", format!("z{i}")]));
        assert_eq!(l["steps"], z["steps"]);
        assert_eq!(z["steps"][0]["id"], "acquired");
        let guard = l["if"].as_str().unwrap();
        assert!(guard.contains(&format!("needs.z{i}.outputs.ready != '1'")));
        assert!(guard.contains("!cancelled()"));
    }
    assert_eq!(full[3]["env"]["RUSTFLAGS"], "-Ctarget-cpu=native");
    let extra = full[3]["jobs"]
        .as_object()
        .unwrap()
        .iter()
        .filter(|(id, _)| id.starts_with('z'))
        .flat_map(|(_, job)| job["steps"].as_array().unwrap())
        .filter(|step| {
            step["if"]
                .as_str()
                .is_some_and(|v| v.contains("inputs.extended"))
        })
        .map(|s| s["name"].clone())
        .collect::<Vec<_>>();
    assert_eq!(
        extra,
        vec![
            json!("proof.bundle"),
            json!("ecosystem.deps"),
            json!("ecosystem.bundle")
        ]
    );
    assert_eq!(
        full[3]["on"]["workflow_dispatch"]["inputs"]["extended"]["default"],
        false
    );
    assert_eq!(full[3]["permissions"], json!({"contents":"read"}));
    assert_eq!(a.request(&json!([30, [128, 48], []])), Err((26, 0)));
    for steps in [
        vec![1, 0, 0, 11],
        vec![1, 0, 0, 127],
        vec![1, 0, 0, 0],
        vec![1, 1, 0],
        vec![1, 0, 2],
        vec![46, 0, 0],
        vec![1, 0, 0, 3, 13, 1],
    ] {
        let bytes = steps
            .into_iter()
            .flat_map(|v| [v + 128, 48])
            .collect::<Vec<_>>();
        let job = json!([
            1,
            2,
            [],
            [[1, 1], [1, 0], [35, 0, 1], [3, bytes], [49, 2, 3, 3]]
        ]);
        let src = &a.request(&json!([19, job])).unwrap()[1];
        assert_eq!(a.request(&json!([30, src, []])), Err((35, 0)));
    }
}

#[test]
fn evidence_has_bounded_isolated_replay() {
    let mut a = Agent::open(None).unwrap();
    let script: Value = serde_json::from_str(include_str!("../ci/2.json")).unwrap();
    let reply = a.request(&json!([31, script])).unwrap();
    let rows = &reply[2];
    assert_eq!(rows[0][4][1][0][2], json!([0, [0, 8]]));
    assert_eq!(rows[0][4][1][1][2], json!(null));
    assert_eq!(rows[6][4], json!([9, 1, [[5], [0], [9], [7]]]));
    assert_eq!(rows[7][4][2], json!([13, 17, 17]));
    assert_eq!(rows[9][4][3], json!([-1, 7, 2]));
    assert_eq!(a.request(&json!([25])).unwrap(), json!([25, 16]));
    assert_eq!(a.request(&json!([7, 1])), Err((14, 0)));
    assert_eq!(
        a.request(&json!([32, script, reply[1]])).unwrap(),
        json!([32, reply[1], 10])
    );
    assert_eq!(a.request(&json!([32, script, "x"])), Err((31, 0)));
    for bad in [
        json!([[31, []]]),
        json!([[32, [], ""]]),
        json!([[0,{"0":[0]}]]),
        json!([[0,{"0":[]} ]]),
    ] {
        assert_eq!(a.request(&json!([31, bad])), Err((36, 0)));
    }
    let lost = a
        .request(&json!([33, [[[0, 1], 3], [[1, 0], 2]], [], [32, 41], 5]))
        .unwrap();
    assert_eq!(lost[2], json!([-1, 32, 5]));
    for counters in lost[1].as_array().unwrap() {
        let items = counters.as_array().unwrap();
        assert_eq!(
            items[0],
            items[1..].iter().map(|v| v.as_u64().unwrap()).sum::<u64>()
        );
    }
    let exhausted = a
        .request(&json!([
            35,
            [[[0, 3], 3], [[4, 0], 4]],
            [[[3, 5], 5]],
            [],
            [32, 37],
            3
        ]))
        .unwrap();
    assert_eq!(exhausted[2], json!([-1, 32, 3]));
}

#[test]
fn cost_gate_tracks_growth_without_unsigned_wrap() {
    let mut a = Agent::open(None).unwrap();
    let result = a
        .request(&json!([
            55,
            [[2, u64::MAX, 8], [1, 8, u64::MAX], [27, 8, 1]],
            [[2, 0, 10], [1, 80, 32], [8, 0, 0]]
        ]))
        .unwrap();
    assert_eq!(
        result[1],
        json!([
            [1, 8, u64::MAX, [0, u64::MAX - 32, 72, 0]],
            [2, u64::MAX, 8, [u64::MAX, 0, 0, 2]],
            [27, 8, 1, null]
        ])
    );
    assert_eq!(result[2][0], json!([[u64::MAX, 2], [8, 1], [8, 27]]));
    assert_eq!(result[2][1][0], json!([u64::MAX, 1]));
    assert_eq!(result[2][2], json!([[u64::MAX, 2]]));
    assert_eq!(result[2][3], json!([[u64::MAX - 32, 1]]));
    let sample = a.tool(&json!({"q":"cost"}));
    let view = a.tool(&sample["data"][0]["example"]);
    assert_eq!(view["data"][0], json!([1, 2, 1, 1]));
    for v in [
        json!([[0, 1, 2], [0, 1, 3]]),
        json!([[2, 3]]),
        json!([[0, 1, -1]]),
        json!(vec![[0, 0, 0]; 257]),
    ] {
        assert!(a.request(&json!([55, v, []])).is_err());
        assert!(a.request(&json!([55, [], v])).is_err());
    }
}

#[test]
fn main_is_composed_from_the_native_and_correctness_graphs() {
    let mut a = Agent::open(None).unwrap();
    let mut request = a.request(&json!([30, 3])).unwrap();
    let out = a.request(&request).unwrap();
    let file = include_str!("../.github/workflows/0.yml");
    assert_eq!(wtn_zyme::author::render(&out[3]).unwrap(), file.as_bytes());
    assert!(!file.contains("python"));
    assert_eq!(out[3]["on"]["push"]["branches"], json!(["main"]));
    assert_eq!(out[3]["on"]["pull_request"], json!({}));
    let jobs = &out[3]["jobs"];
    assert_eq!(jobs.as_object().unwrap().len(), 9);
    let registry: Value = serde_json::from_str(include_str!("../checks.json")).unwrap();
    let entry: Value = serde_json::from_str(include_str!("../AGENTS.md")).unwrap();
    let ci = &registry["ci"];
    assert_eq!(ci["source"], entry["integration"]["ci"]["generate"]);
    assert_eq!(a.request(&ci["source"]).unwrap(), request);
    assert_eq!(
        ci["manual"]["runner"],
        out[3]["on"]["workflow_dispatch"]["inputs"]["runner"]["options"]
    );
    assert_eq!(registry["tools"]["attest"], ci["record"]);
    assert!(!registry["tools"].to_string().contains("python"));
    for group in ["verify", "perf"] {
        for link in registry["tools"][group].as_array().unwrap() {
            let steps = jobs[link[0].as_str().unwrap()]["steps"].as_array().unwrap();
            assert_eq!(steps.iter().filter(|s| s["name"] == link[1]).count(), 1);
        }
    }
    let native: Value = serde_json::from_str(include_str!("../.github/workflows/1.yml")).unwrap();
    let checks: Value = serde_json::from_str(include_str!("../.github/workflows/2.yml")).unwrap();
    for prefix in ["z", "l"] {
        for i in 0..4 {
            let name = format!("{prefix}{i}");
            let mut expected = native["jobs"][&name].clone();
            if i == 0 {
                let steps = expected["steps"].as_array_mut().unwrap();
                assert_eq!(steps[9]["name"], "test");
                let source = checks["jobs"][&name]["steps"].as_array().unwrap();
                let last = source.iter().position(|s| s["name"] == "replay").unwrap();
                let insert = &source[8..=last];
                steps.splice(9..=9, insert.iter().cloned());
            }
            assert_eq!(jobs[&name], expected);
        }
    }
    request[2] = json!([0]);
    assert_eq!(a.request(&request), Err((35, 0)));
    let mut wrong = a.request(&json!([30, 2])).unwrap();
    wrong[3] = json!(3);
    assert_eq!(a.request(&wrong), Err((35, 0)));
}

#[test]
fn native_job_is_closed_and_reproducible() {
    let mut a = Agent::open(None).unwrap();
    let src = a.request(&json!([30, 1])).unwrap();
    let out = a.request(&src).unwrap();
    let workflow = &out[3];
    assert_eq!(
        *workflow,
        serde_json::from_str::<Value>(include_str!("../.github/workflows/1.yml")).unwrap()
    );
    assert_eq!(
        workflow["on"],
        json!({"push":{"branches":["native/arm64"]}})
    );
    assert_eq!(out[1].as_array().unwrap().len(), 4);
    assert!(!workflow.to_string().contains("python"));
    let mut spec = a.request(&json!([30])).unwrap()[1][32][3]["job"].clone();
    let bytes = spec[3][1][1].as_array_mut().unwrap();
    let pos = bytes.iter().position(|op| op == 161).unwrap();
    bytes[pos] = json!(134);
    let wrong = a.request(&json!([19, spec])).unwrap();
    assert_eq!(a.request(&json!([30, wrong[1], []])), Err((35, 0)));
}

#[test]
fn correctness_lane_is_compiled_and_cannot_import_cost_stages() {
    let mut a = Agent::open(None).unwrap();
    let mut src = a.request(&json!([30, 2])).unwrap();
    let product = a.request(&src).unwrap();
    let workflow = &product[3];
    assert_eq!(
        *workflow,
        serde_json::from_str::<Value>(include_str!("../.github/workflows/2.yml")).unwrap()
    );
    assert_eq!(
        workflow["on"],
        json!({"push":{"branches":["native/check"]}})
    );
    assert_eq!(product[1].as_array().unwrap().len(), 1);
    assert_eq!(product[1][0][3], json!([0, 1, 2, 4, 5, 39, 13]));
    let j = &workflow["jobs"];
    assert_eq!(j["z0"]["steps"], j["l0"]["steps"]);
    let steps = j["z0"]["steps"].as_array().unwrap();
    assert_eq!(
        j["host"]["steps"][1]["env"]["ZYME_BEFORE"],
        "${{ github.event.before }}"
    );
    assert_eq!(
        j["host"]["outputs"]["original"],
        "${{ steps.route.outputs.original }}"
    );
    let main = a.request(&json!([30, 3])).unwrap();
    let main = a.request(&main).unwrap();
    for tag in ["z0", "l0"] {
        assert_eq!(j[tag]["timeout-minutes"], product[1][0][2]);
        assert_eq!(
            j[tag]["timeout-minutes"],
            main[3]["jobs"][tag]["timeout-minutes"]
        );
    }
    let depth = wtn_zyme::span::MAX + 1;
    assert_eq!(j["host"]["steps"][0]["with"]["fetch-depth"], depth);
    for tag in ["z0", "l0"] {
        assert_eq!(j[tag]["steps"][10]["env"]["ZYME_DEPTH"], depth.to_string());
        assert_eq!(
            j[tag]["steps"][10]["env"]["ZYME_BEFORE"],
            j["host"]["steps"][1]["env"]["ZYME_BEFORE"]
        );
        assert_eq!(
            j[tag]["steps"][10]["env"]["ZYME_ORIGINAL"],
            "${{ needs.host.outputs.original }}"
        );
    }
    assert_eq!(steps[8]["id"], "index_slot");
    assert!(
        steps[8]["if"]
            .as_str()
            .unwrap()
            .contains("github.event_name == 'push'")
    );
    assert_eq!(steps[9]["with"]["path"], "target/zyme-scip");
    assert_eq!(steps[9]["uses"], steps[2]["uses"]);
    assert!(
        steps[9]["with"]["key"]
            .as_str()
            .unwrap()
            .ends_with("${{ steps.index_slot.outputs.slot }}")
    );
    assert_eq!(steps[10]["run"], "sh ci/queue.sh");
    let end = steps.len() - 1;
    assert_eq!(steps[end - 2]["run"], "sh ci/relations.sh");
    assert_eq!(steps[end - 1]["run"], "sh ci/replay.sh");
    assert_eq!(
        j["host"]["outputs"]["verified"],
        "${{ steps.route.outputs.verified }}"
    );
    for job in ["z0", "l0"] {
        assert_eq!(
            j[job]["env"]["ZYME_VERIFIED"],
            "${{ needs.host.outputs.verified }}"
        )
    }
    assert!(
        steps[end]["uses"]
            .as_str()
            .unwrap()
            .starts_with("actions/upload-artifact@")
    );
    let mut misrouted = src.clone();
    misrouted.as_array_mut().unwrap().pop();
    assert_eq!(a.request(&misrouted), Err((35, 0)));
    assert_eq!(steps[7]["name"], "clippy");
    for command in [
        "observe.sh",
        "summary.sh",
        "python",
        "bench",
        "--release",
        "ZYME_PHASE",
    ] {
        assert!(!workflow.to_string().contains(command))
    }
    let k = src[1]
        .as_array()
        .unwrap()
        .iter()
        .position(|n| n == 133)
        .unwrap();
    src[1][k] = json!(135);
    assert_eq!(a.request(&src), Err((35, 0)));
    let mut wide = a.request(&json!([30, 1])).unwrap();
    wide.as_array_mut().unwrap().push(json!(2));
    assert_eq!(a.request(&wide), Err((26, 0)));
}
