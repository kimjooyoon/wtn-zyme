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
