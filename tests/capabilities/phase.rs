include!("phase/batch.rs");
include!("phase/lowering.rs");
include!("phase/windows.rs");
include!("phase/commit.rs");
include!("phase/snapshot.rs");
#[test]
fn phase_sweep_compiles_scoped_windows_without_acquiring_authority() {
    let mut a = fresh();
    let plan = all(&mut a, json!(["show", "phase_sweep"]));
    let host = all(&mut a, json!(["show", plan[1]["host"]]));
    let costs = all(&mut a, json!(["show", host[2]["costs"]]));
    let abi: Value = serde_json::from_str(include_str!("../../bridge/protocol.json")).unwrap();
    let spec = &abi["matched"]["phase_sweep"];
    assert_eq!(host[0][2], "needs_bridge");
    assert_eq!(host[1]["compile"], plan[0][0]);
    assert_eq!(spec["argv"], host[1]["argv"]);
    assert!(abi["argv"].as_array().unwrap().contains(&spec["argv"]));
    assert_eq!(spec["compile"], plan[1]["wire"]);
    assert_eq!(host[2]["cache_B"], json!([0, 2048, 16384]));
    assert_eq!(host[2]["overflow"], "tree_replay");
    assert_eq!(host[2]["labels"], 12);
    assert_eq!(spec["out"], plan[1]["out"]);
    assert_eq!(costs[1]["query"], json!(["work", "phase_sweep"]));
    assert_eq!(costs[1]["probe"], json!([13, 96]));
    assert_eq!(host[1]["dispatch"], false);
    let q = &plan[2]["example"];
    let result = a.request(q).unwrap();
    let task=a.tool(&json!({"call":"task","args":["run",plan[2]["task"],[q[2],q[3],q[4]]],"tokens":512,"remaining":4096}));
    assert_eq!(task["data"], json!([result]));
    let shape = json!([q[3], [0, 511], [20, 12, 1280, 768, 4], 4096]);
    assert_eq!(result[2], shape);
    assert_eq!(result[3], 48);
    assert_eq!(result[6], false);
}

#[test]
fn phase_index_preserves_the_sealed_frame_and_exposes_costs_without_authority() {
    let mut a = fresh();
    let plan = all(&mut a, json!(["show", "phase_reduce"]));
    let host = all(&mut a, json!(["show", plan[1]["index"]]));
    let costs = all(&mut a, json!(["show", host[2]["costs"]]));
    let abi: Value = serde_json::from_str(include_str!("../../bridge/protocol.json")).unwrap();
    let spec = &abi["matched"]["phase_index"];
    assert_eq!(host[0][2], "needs_bridge");
    assert_eq!(plan[0][0], host[1]["inspect"]);
    assert_eq!(spec["argv"], host[1]["argv"]);
    assert!(abi["argv"].as_array().unwrap().contains(&spec["argv"]));
    assert_eq!(spec["inspect"], plan[1]["wire"]);
    assert_eq!(spec["frame"], "#/matched/phase/frame");
    assert_eq!(costs[1]["query"], json!(["work", "phase_reduce"]));
    assert_eq!(costs[1]["prior"], json!(["work", "phase_index"]));
    assert_eq!(costs[2]["gate"], "both");
    assert_eq!(plan[1]["authority"], json!([]));
    assert_eq!(host[1]["dispatch"], false);
    let receipt = a.request(&plan[2]["example"]).unwrap();
    assert_eq!(
        receipt,
        json!([
            64,
            125,
            [1, [32768, 1024], [0, 1023], "a".repeat(64)],
            [16, 0],
            false
        ])
    );
}

#[test]
fn phase_scan_is_discoverable_compilable_and_authority_free() {
    use wtn_zyme::book::phase::{Plan, seal};
    let mut a = fresh();
    let shown = all(&mut a, json!(["show", "phase_scan"]));
    let plan = &shown[1];
    let host = all(&mut a, json!(["show", plan["host"]]));
    assert_eq!(host[0][2], "needs_bridge");
    assert_eq!(host[1]["compile"], shown[0][0]);
    let abi: Value = serde_json::from_str(include_str!("../../bridge/protocol.json")).unwrap();
    let def = &abi["matched"]["phase"];
    assert!(abi["argv"].as_array().unwrap().contains(&host[1]["argv"]));
    assert_eq!(host[1]["argv"], def["argv"]);
    for key in ["mask", "out"] {
        assert_eq!(shown[2][key], def[key]);
    }
    assert_eq!(plan["max"], def["max"]);
    assert_eq!(plan["wire"], def["compile"]);
    let mut q = plan["example"].clone();
    let result = a.request(&q).unwrap();
    let task=a.tool(&json!({"call":"task","args":["run",plan["task"],[q[2],q[3],q[4],q[5]]],"tokens":512,"remaining":4096}));
    assert_eq!(task["data"], json!([result]));
    assert_eq!(result[6], false);
    assert_eq!(result[2], json!([7, 32768, 32768, [1, 65535]]));
    let bytes = hex::decode(result[5].as_str().unwrap()).unwrap();
    let program = Plan::open(&bytes, &seal(&bytes)).unwrap();
    assert_eq!(program.segments().count(), 32768);
    assert_eq!(result[4], hex::encode(seal(&bytes)));
    q[5] = 89.into();
    let limited = a.request(&q).unwrap();
    assert!(limited[5].is_null());
    assert_eq!(limited[4], result[4]);
    q[2] = json!("b".repeat(64));
    assert_ne!(a.request(&q).unwrap()[4], result[4]);
    q[4] = json!([[0, -1, 2, 1]]);
    assert!(a.request(&q).is_err());
}

#[test]
fn phase_commit_roundtrips_the_task_program_and_approved_binary() {
    use wtn_zyme::book::{fused, post};
    let mut a = fresh();
    let info = all(&mut a, json!(["show", "commit_phases"]));
    let plan = &info[1];
    let host = all(&mut a, json!(["show", plan["host"]]));
    assert_eq!(host[0][2], "needs_bridge");
    assert_eq!(host[1]["compile"], info[0][0]);
    let costs = all(&mut a, json!(["show", host[1]["costs"]]));
    assert_eq!(costs[1]["query"], json!(["work", "phase_commit"]));
    let api: Value = serde_json::from_str(include_str!("../../bridge/protocol.json")).unwrap();
    let def = &api["matched"]["phase_commit"];
    assert_eq!(plan["wire"], def["compile"]);
    assert_eq!(host[1]["argv"], def["argv"]);
    assert_eq!(plan["out"], def["out"]);
    assert_eq!(plan["max"], def["max"]);
    assert_eq!(host[1]["uncertain"], def["uncertain"]);
    assert!(api["argv"].as_array().unwrap().contains(&host[1]["argv"]));
    let mut q = info[2]["example"].clone();
    let out = a.request(&q).unwrap();
    let task=a.tool(&json!({"call":"task","args":["run",info[2]["task"],[q[2],q[3],q[4],q[5],q[6]]],"tokens":512,"remaining":4096}));
    assert_eq!(task["data"], json!([out]));
    let job: Value = serde_json::from_str(include_str!("../../bridge/program.json")).unwrap();
    let args = json!([[2, 9, 0, 2, 4], [5, 9, 20, 2, 1]]);
    assert_eq!(
        a.request(&json!([64, 113, q[2], job, args, 7, q[5], q[6]]))
            .unwrap(),
        out
    );
    let frame = hex::decode(out[3].as_str().unwrap()).unwrap();
    let pin = [0xaa; 32];
    let tag = post::seal(113, &pin, &frame);
    assert_eq!(out[1], json!([113, 3, q[2], hex::encode(tag)]));
    assert_eq!(out[2], json!([2, 9, 3, 3, 67]));
    assert_eq!(out[4], false);
    q[6] = 133.into();
    assert!(a.request(&q).unwrap()[3].is_null());
    assert!(a.prepare_commit(&q).is_err());
    q[6] = 0.into();
    let stub = a.request(&q).unwrap();
    let direct = || a.prepare_commit(&q).unwrap();
    assert_eq!(direct().header(), stub);
    assert!(direct().release(&tag, 66).is_err());
    assert!(direct().release(&[0; 32], 67).is_err());
    assert_eq!(direct().release(&tag, 67).unwrap(), frame);
    let other = all(&mut a, json!(["show", "commit_scatter"]));
    let approved = out[1][3].as_str().unwrap();
    let wrong = direct_emit(&other[3]["emit"]["argv"], &q, approved, frame.len());
    assert!(!wrong.status.success() && wrong.stdout.is_empty());
    let args = &info[3]["emit"]["argv"];
    assert_eq!(args[1], q[1]);
    let wire = direct_emit(args, &q, approved, frame.len());
    assert!(wire.status.success() && wire.stderr.is_empty());
    assert_eq!(wire.stdout, frame);
    for held in [
        direct_emit(args, &q, approved, frame.len() - 1),
        direct_emit(args, &q, &"0".repeat(64), frame.len()),
    ] {
        assert!(!held.status.success() && held.stdout.is_empty());
    }
    let mut buf = Vec::new();
    let mut reader = fused::Pending::start_phase(&frame[..], &mut buf, &pin, &tag).unwrap();
    assert_eq!(
        reader.by_ref().collect::<Result<Vec<_>, _>>().unwrap(),
        vec![[2, 9, 0, 6], [5, 9, 20, 3]]
    );
    let reads = reader.verify_phase().unwrap();
    assert_eq!(reads.revision(), pin);
    assert_eq!(reads.bounds(), [19, 21]);
    assert!(fused::Pending::start(&frame[..], &mut Vec::new(), &pin, &tag).is_err());
}

#[test]
fn phase_commit_checks_the_entire_stream_and_bounds_before_returning() {
    use wtn_zyme::book::fused;
    let a = fresh();
    let pin = [1; 32];
    let rev = hex::encode(pin);
    let rows = vec![[3u64, 7, 0, 1]; 65536];
    let spans = vec![[65535, 0, 1, 64]; 512];
    let q = json!([64, 113, rev, rows, 1, spans, 0]);
    let prepared = a.prepare_commit(&q).unwrap();
    let meta = prepared.header();
    let mut tag = [0; 32];
    hex::decode_to_slice(meta[1][3].as_str().unwrap(), &mut tag).unwrap();
    let frame = prepared.release(&tag, fused::PHASE_LIMIT).unwrap();
    assert_eq!(frame.len(), fused::PHASE_LIMIT);
    let mut header = Vec::new();
    let mut pending = fused::Pending::start_phase(&frame[..], &mut header, &pin, &tag).unwrap();
    assert_eq!(pending.count_words(), 65536);
    assert_eq!(pending.next().unwrap().unwrap(), [3, 7, 0, 1]);
    assert_eq!(pending.verify_phase().unwrap().shape(), [32768, 512]);
    assert_eq!(header.len(), 6 + 5155);
    let mut bad = frame;
    *bad.last_mut().unwrap() ^= 1;
    let reader = fused::Pending::start_phase(&bad[..], &mut header, &pin, &tag).unwrap();
    assert!(matches!(reader.verify_phase(), Err((31, 0))));
}

#[test]
fn event_commit_joins_admission_graph_exact_bytes_and_results() {
    use sha2::{Digest, Sha256};
    use wtn_zyme::book::fused::events;
    let mut a = fresh();
    let graph = all(&mut a, json!(["show", "wtn-zyme#commit_events"]));
    let host = all(&mut a, json!(["show", graph[1]["host"]]));
    let costs = all(&mut a, json!(["show", host[1]["costs"]]));
    assert_eq!(costs[1]["query"], json!(["work", "event_commit"]));
    let protocol: Value = serde_json::from_str(include_str!("../../bridge/protocol.json")).unwrap();
    let spec = &protocol["matched"]["event_commit"];
    assert_eq!(graph[1]["wire"], spec["compile"]);
    for key in ["max", "out"] {
        assert_eq!(graph[1][key], spec[key]);
    }
    assert_eq!(host[0][2], "needs_bridge");
    assert_eq!(host[1]["compile"], graph[0][0]);
    for key in [
        "argv",
        "stale",
        "refused",
        "uncertain",
        "stdout",
        "dispatch",
        "retry",
    ] {
        assert_eq!(host[1][key], spec[key]);
    }
    assert_eq!(host[2]["host"], spec["host"]);
    assert!(
        protocol["argv"]
            .as_array()
            .unwrap()
            .contains(&host[1]["argv"])
    );
    let mut q = graph[2]["example"].clone();
    assert_eq!(q[3], a.request(&json!([45, q[4]])).unwrap()[1]);
    let events = a.request(&json!([46, q[3], q[4], q[5]])).unwrap();
    let plain: Vec<u8> = serde_json::from_value(events[1].clone()).unwrap();
    assert_eq!(plain, b"deposit p 30\nday\n");
    let approved = Sha256::digest(&plain).into();
    let reply = a.request(&q).unwrap();
    let task=a.tool(&json!({"call":"task","args":["run",graph[3]["task"],&q.as_array().unwrap()[2..]],"tokens":512,"remaining":8192}));
    assert_eq!(task["data"], json!([reply]), "{task}");
    let frame = hex::decode(reply[3].as_str().unwrap()).unwrap();
    let tag = reply[1][3].as_str().unwrap();
    let seal = hex::decode(tag).unwrap().try_into().unwrap();
    assert_eq!(reply[2], json!([2, 131074, 3, 3, frame.len()]));
    assert_eq!(reply[4], false);
    let order = events::Batch::open(&frame, &[0xaa; 32], &seal, &approved).unwrap();
    assert_eq!(order.statements.as_bytes(), plain);
    assert_eq!(order.verbs, 131074);
    assert_eq!(order.reads.bounds(), [0, 2]);
    assert_eq!(order.count, 2);
    assert!(a.prepare_commit(&q).is_err());
    q[8] = 0.into();
    let emit = &graph[4]["emit"]["argv"];
    let bytes = direct_emit(emit, &q, tag, frame.len());
    assert!(bytes.status.success());
    assert_eq!(bytes.stdout, frame);
    let wrong = direct_emit(&json!([64, 113]), &q, tag, frame.len());
    assert!(!wrong.status.success() && wrong.stdout.is_empty());
    q[5][0] = 31.into();
    let altered = a.prepare_commit(&q).unwrap();
    assert!(altered.release(&seal, frame.len()).is_err());
    q[3] = json!("0".repeat(64));
    assert!(a.prepare_commit(&q).is_err());
    q[4][0] = json!(1);
    q[3] = a.request(&json!([45, q[4]])).unwrap()[1].clone();
    assert!(a.prepare_commit(&q).is_err());
}

#[test]
fn event_commit_refuses_dangling_values_and_checks_the_entire_dag() {
    let mut a = fresh();
    let src = json!([2, vec![json!([5, 17, []]); 4096]]);
    let spec = a.request(&json!([45, src])).unwrap();
    let q = json!([
        64,
        114,
        "0".repeat(64),
        spec[1],
        src,
        [],
        1,
        [[0, 0, 1, 1]],
        0
    ]);
    let compiled = a.prepare_commit(&q).unwrap();
    assert_eq!(compiled.header()[2], json!([4096, 131072, 1, 1, 16433]));
    for src in [
        json!([2, [[0, 0, 1], [5, 17, []]]]),
        json!([2, [[5, 1, [0]]]]),
        json!([2, vec![json!([5, 17, []]); 4097]]),
    ] {
        assert!(a.request(&json!([45, src])).is_err());
    }
}

#[test]
fn layout_dry_run_binds_the_same_scan_without_any_ledger() {
    let mut a = fresh();
    let info = all(&mut a, json!(["show", "phase_layout"]));
    let spec = &info[1];
    assert_eq!(spec["dispatch"], false);
    let mut req = info[2]["example"].clone();
    let shape = a.request(&req).unwrap();
    let task=a.tool(&json!({"call":"task","args":["run",info[2]["task"],[req[2],req[3],req[4]]],"tokens":512,"remaining":4096}));
    assert_eq!(task["data"], json!([shape]));
    assert_eq!(shape[5], json!([2, 1, 0]));
    let scan = a
        .request(&json!([64, 112, req[2], req[3], req[4], 0]))
        .unwrap();
    assert_eq!(scan[4], shape[2]);
    assert_eq!(shape[6], false);
    for (mask, span, expected) in [
        (1, [0, 0, 1, 32768], [0, 0, 0]),
        (4, [0, 0, 1, 17], [1, 0, 17]),
        (4, [0, 0, 1, 18], [2, 1, 0]),
        (4, [0, 1, 100, 1], [3, 12, 0]),
        (6, [0, 1, 100, 1], [3, 12, 100]),
        (7, [65535, -1, 1024, 32], [2, 1024, 32768]),
    ] {
        req[3] = json!(mask);
        req[4] = json!([span]);
        let view = a.request(&req).unwrap();
        assert_eq!(view[5], json!(expected));
        assert_ne!(view[2], shape[2]);
    }
    req[4] = json!([[65535, 1, 2, 1]]);
    assert!(a.request(&req).is_err());
    req[4] = json!([[0, 0, 1, 32769]]);
    assert!(a.request(&req).is_err());
    let costs = all(&mut a, json!(["show", spec["costs"]]));
    assert_eq!(costs[1]["query"], json!(["work", "phase_layout"]));
    let storage = all(&mut a, json!(["show", "pair_storage"]));
    assert_eq!(storage[1]["decode"][2], 83);
}

#[path = "event_recovery.rs"]
mod event_recovery;

#[test]
fn phase_pack_compiles_the_same_approved_request_as_explicit_spans() {
    let mut a = fresh();
    let scan = all(&mut a, json!(["show", "phase_scan"]));
    let pack = all(&mut a, scan[2]["infer_spans"].clone());
    assert_eq!(pack[0][1], "phase_pack");
    let q = &pack[2]["example"];
    let v = a.request(q).unwrap();
    assert_eq!(v[4], json!([[9, -3, 3, 2]]));
    assert_eq!(v[2], json!([6, 6, 3, 1, true]));
    let task=a.tool(&json!({"call":"task","args":["run",pack[2]["task"],[q[2],q[3]]],"tokens":512,"remaining":4096}));
    assert_eq!(task["data"], json!([v]));
    let mut auto = pack[2]["inline"].clone();
    let prepared = a.request(&auto).unwrap();
    auto[4] = v[4].clone();
    assert_eq!(a.request(&auto).unwrap(), prepared);
    let cost = all(&mut a, json!(["show", pack[2]["costs"]]));
    assert_eq!(cost[1]["query"], json!(["work", "phase_pack"]));
    for (key, index) in [
        ("commit_phases", 5),
        ("commit_events", 7),
        ("phase_layout", 4),
    ] {
        let mut original = all(&mut a, json!(["show", key]))[2]["example"].clone();
        original[index] = v[4].clone();
        let expected = a.request(&original).unwrap();
        original[index] = json!([123, q[2]]);
        assert_eq!(a.request(&original).unwrap(), expected);
        if index != 4 {
            let last = original.as_array().unwrap().len() - 1;
            original[last] = json!(0);
            let seal = hex::decode(expected[1][3].as_str().unwrap())
                .unwrap()
                .try_into()
                .unwrap();
            let bytes = a
                .prepare_commit(&original)
                .unwrap()
                .release(&seal, usize::MAX)
                .unwrap();
            assert_eq!(hex::encode(bytes), expected[3]);
            original[index][1][5] = json!(4);
            assert!(
                a.prepare_commit(&original)
                    .unwrap()
                    .release(&seal, usize::MAX)
                    .is_err()
            );
        }
    }
}
#[path = "event_history.rs"]
mod event_history;
