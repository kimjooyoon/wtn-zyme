#[test]
fn snapshot_task_has_exact_cost_scope_and_precommit_recovery() {
    let mut a = fresh();
    let doc: Value = serde_json::from_str(include_str!("../../../bridge/protocol.json")).unwrap();
    let spec = &doc["matched"]["event_snapshot"];
    let plan = all(&mut a, json!(["show", "commit_snapshot"]));
    let prep = all(&mut a, json!(["show", plan[1]["preflight"]]));
    let host = all(&mut a, json!(["show", plan[1]["host"]]));
    let cost = all(&mut a, json!(["show", plan[1]["costs"]]));
    for (k, row) in [
        ("compile", &plan),
        ("prepare", &prep),
        ("host", &host),
        ("costs", &cost),
    ] {
        assert_eq!(spec[k], json!(&row[1..3]));
    }
    assert_eq!(
        doc["argv"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|v| v[0] == 142)
            .collect::<Vec<_>>(),
        [&host[1]["argv"]]
    );
    assert_eq!(
        doc["matched"]["event_recovery"]["snapshot"],
        plan[2]["ticket"]
    );
    assert_eq!(doc["matched"]["event_resume"]["limits"]["snapshot"][0], 142);
    assert_eq!(host[2]["uncertain"], 21);
    assert_eq!(cost[1]["probe"], json!([13, 109]));
    let q = &plan[2]["example"];
    let r = &prep[2]["example"];
    let quote = a.request(q).unwrap();
    let ready = a.request(r).unwrap();
    assert_eq!(ready[2], quote);
    assert_eq!(quote[2][5], json!([141, 7, 0, 7, 1160]));
    assert_eq!(ready[3][4], 12);
    assert_eq!(ready[3][3][3][4], 25);
    assert!(ready[3][3][4].is_null());
    assert_eq!(
        ready[3][2],
        a.request(&json!([64, 117, r[7], r[8], q])).unwrap()
    );
    for (row, target) in [(&plan, quote), (&prep, ready.clone())] {
        let mut args = row[2]["example"].as_array().unwrap()[2..].to_vec();
        if row[1]["task"] == "commit_snapshot" {
            args.pop();
        }
        let reply=a.tool(&json!({"call":"task","args":["run",row[1]["task"],args],"tokens":1600,"remaining":4096}));
        assert_eq!(reply["data"], json!([target]), "{reply}");
    }
    let mut s = r.clone();
    s[6] = json!("phases c1 c1 c2 c3\n");
    let altered = a.request(&s).unwrap();
    assert_ne!(altered[2][1][3], ready[2][1][3]);
    assert_ne!(altered[3][2][2], ready[3][2][2]);
    assert_eq!(altered[3][2][3][2][0][4], ready[3][2][3][2][0][4]);
    for (k, v) in [
        (6, json!("phases c1\nphase_runs c2\n")),
        (7, json!(-1)),
        (8, json!("00".repeat(32))),
        (9, json!(-1)),
    ] {
        let mut bad = r.clone();
        bad[k] = v;
        assert!(a.request(&bad).is_err());
    }
}

#[test]
fn snapshot_stream_full_width_has_separate_binary_read_and_write_grants() {
    use wtn_zyme::book::fused::snapshot::{Commit, native};
    let mut a = fresh();
    let hello = all(&mut a, json!(["show", "snapshot_prepare"]));
    let mut input = hello[2]["example"].clone();
    input[6] = Value::Null;
    let ids = " c65535 c0".repeat(16384);
    let text = format!("phase_counts{ids}\nphases{ids}\nphase_runs{ids}\n");
    let body = format!("{input}\n{text}");
    let mut buf = vec![];
    let mut run = |op: &str, args: &[String], body: &[u8]| {
        buf.clear();
        let r = native(op, args, body, &mut buf);
        assert!(r.is_ok() || buf.is_empty());
        r.map(|_| buf.clone())
    };
    let raw = run("143", &[], body.as_bytes()).unwrap();
    assert!(raw.len() < 1024);
    let ready: Value = serde_json::from_slice(&raw).unwrap();
    assert_eq!(ready[3][4], 98304);
    assert_eq!(ready[2][2][5], json!([141, 7, 0, 65535, 66688]));
    let tag = ready[2][1][3].as_str().unwrap().to_owned();
    let grant = ready[3][2][2].as_str().unwrap().to_owned();
    let size = ready[2][2][4].as_u64().unwrap();
    let width = ready[3][3][3][4].as_u64().unwrap();
    assert_eq!(width, 65553);
    let mut request = input.as_array().unwrap()[..7].to_vec();
    request[1] = json!(142);
    request.push(json!(0));
    let w = format!("{}\n{text}", json!(request));
    let mut frames = vec![];
    for (op, src, key, other, cap) in [
        ("142", &w, &tag, &grant, size),
        ("143", &body, &grant, &tag, width),
    ] {
        assert!(run(op, &[other.clone(), cap.to_string()], src.as_bytes()).is_err());
        assert!(run(op, &[key.clone(), (cap - 1).to_string()], src.as_bytes()).is_err());
        let args = [key.clone(), cap.to_string()];
        let data = run(op, &args, src.as_bytes()).unwrap();
        assert_eq!(data.len() as u64, cap);
        assert!(run(op, &args, &src.as_bytes()[..src.len() - 1]).is_err());
        assert!(run(op, &args, format!("{src}x").as_bytes()).is_err());
        frames.push(data);
    }
    let digest = |v: &str| -> [u8; 32] { hex::decode(v).unwrap().try_into().unwrap() };
    let batch = Commit::open_snapshot(
        &frames[0],
        &digest(input[2].as_str().unwrap()),
        &digest(&tag),
        &digest(input[8].as_str().unwrap()),
    )
    .unwrap();
    assert_eq!(batch.reads.reads(), 98304);
    assert_eq!(&frames[0][2..4], &32768u16.to_le_bytes());
    assert_eq!(&frames[1][12..14], &32768u16.to_le_bytes());
    assert_eq!(&frames[0][39..39 + 65536], &frames[1][17..]);
    for k in [0, 1, 2, 3, 4, 5, 6, 7] {
        let mut alt = input.clone();
        let mut t = String::new();
        for (j, name) in ["phase_counts", "phases", "phase_runs"].iter().enumerate() {
            if k & (1 << j) != 0 {
                t.push_str(&format!("{name} c5 c4 c3 c2 c1 c0\n"))
            }
        }
        alt[6] = json!(t);
        let v = a.request(&alt);
        if k == 0 {
            assert!(v.is_err())
        } else {
            let q = v.unwrap();
            assert_eq!(q[2][2][5][0], 112);
            assert_eq!(q[2][2][5][1], k);
            assert_eq!(q[3][4], 6 * (k as u32).count_ones());
        }
    }
}

include!("stage.rs");
include!("join.rs");

#[test]
fn session_decision_exposes_observation_only_and_exact_drilldown() {
    let mut a = fresh();
    let rows = all(&mut a, json!(["show", "session_decision"]));
    assert_eq!(
        rows[1]["query"],
        json!(["work", ["decide", "event_session"]])
    );
    assert_eq!(rows[1]["explain"][1][1], rows[1]["pair"][1][1]);
    assert_eq!(rows[1]["explain"][1][2], rows[1]["pair"][1][2]);
    assert_eq!(rows[2]["authority"], json!([]));
    for key in ["retry", "promote", "dispatch"] {
        assert_eq!(rows[2][key], false);
    }
    let costs = all(&mut a, json!(["show", rows[1]["costs"]]));
    assert_eq!(costs[2]["candidate"], 145);
}

#[test]
fn ledger_decision_links_every_route_to_costs_without_authority() {
    use wtn_zyme::book::decision::TABLES;
    let mut a = fresh();
    let rows = all(&mut a, json!(["show","ledger_decision"]));
    assert_eq!(rows[1]["query"],json!(["work",["decide","ledger"]]));
    assert_eq!(rows[1]["routes"],TABLES.len());
    assert_eq!(rows[2]["authority"],json!([]));
    assert_eq!(rows[2]["peer_no_loss"],json!([131,128]));
    for k in ["retry","dispatch","promote"] {
        assert_eq!(rows[2][k],false);
    }
    for (table,_,_,_,host) in TABLES {
        let subject = all(&mut a, json!(["show",host]));
        assert_eq!(subject[0][1],host);
        let costs = all(&mut a, json!(["show",format!("{table}_costs")]));
        assert_eq!(costs[0][1],format!("{table}_costs"));
    }
}
