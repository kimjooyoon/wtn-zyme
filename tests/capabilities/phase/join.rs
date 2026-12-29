mod saved_history {
    use super::*;
    use std::io::{BufReader, Write};
    use std::process::{Command, Stdio};
    use wtn_zyme::book::fused::history::join::{self, Program};
    #[test]
    fn history_join_discovery_and_machine_contract_match() {
        let mut a = fresh();
        let doc: Value =
            serde_json::from_str(include_str!("../../../bridge/protocol.json")).unwrap();
        let spec = &doc["matched"]["history_join"];
        for (field, name, id) in [
            ("compile", "history_join", 1990),
            ("host", "wtn_history_join", 1991),
            ("costs", "history_join_costs", 1992),
        ] {
            let data = all(&mut a, json!(["show", id]));
            assert_eq!(data[0][1], name);
            assert_eq!(spec[field], json!(&data[1..3]));
            assert_eq!(data[2]["retry"], false);
        }
        assert!(
            doc["argv"]
                .as_array()
                .unwrap()
                .contains(&spec["host"][0]["argv"])
        );
        assert_eq!(spec["compile"][0]["limit"], json!([1024, 1024, 122880]));
        assert_eq!(spec["compile"][0]["argv"], json!([64, 146, "count"]));
        assert_eq!(spec["costs"][0]["probe"], json!([13, 112]));
    }
    fn req() -> Value {
        let mut q = all(&mut fresh(), json!(["show", "snapshot_prepare"]))[2]["example"].clone();
        q[9] = json!(245760);
        q
    }
    fn packed(mut q: Value) -> Vec<u8> {
        let read = if q[1] == 143 { &mut q[3] } else { &mut q };
        let body = hex::decode(read[3][4].take().as_str().unwrap()).unwrap();
        [format!("{q}\n").into_bytes(), body].concat()
    }
    fn stream(rows: &[Value]) -> Vec<u8> {
        rows.iter().cloned().flat_map(packed).collect()
    }
    fn call(data: &[u8], args: &[&str]) -> std::process::Output {
        let mut proc = Command::new(env!("CARGO_BIN_EXE_wtn-zyme"))
            .args(["64", "146"])
            .args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        proc.stdin.take().unwrap().write_all(data).unwrap();
        proc.wait_with_output().unwrap()
    }
    #[test]
    fn history_join_preserves_the_existing_grant_and_emits_exact_canonical_bytes() {
        let mut q = req();
        let mut a = fresh();
        let mut tickets = vec![];
        let mut maps = vec![];
        let mut rows = vec![];
        for i in 0..5 {
            q[7] = json!(i * 256);
            if i == 2 {
                q[6] = json!("phases c1 c2 c1\n");
            }
            let r = a.request(&q).unwrap();
            tickets.push(r[3][2].clone());
            maps.push(json!([142, q[6]]));
            rows.push(if i % 2 == 1 { r[3].clone() } else { r });
        }
        let ticket = a.request(&json!([64, 117, tickets])).unwrap();
        let plan = a.request(&json!([64, 120, ticket, maps, 245760])).unwrap();
        let cap = plan[3][4].as_u64().unwrap();
        let expected = json!([64, 146, plan, plan[3][1], false]);
        let query = json!([64, 146, rows, 2 * cap]);
        assert_eq!(a.request(&query).unwrap(), expected);
        let task=a.tool(&json!({"call":"task","args":["run","history_join",[rows,2*cap]],"tokens":512,"remaining":4096}));
        assert_eq!(task["data"], json!([expected]), "{task}");
        let bytes = stream(&rows);
        let p = Program::read(5, BufReader::with_capacity(1, &bytes[..])).unwrap();
        assert_eq!(p.quote(2 * cap).unwrap(), expected);
        let mut quote = expected.clone();
        quote[2][4] = Value::Null;
        assert_eq!(
            a.request(&json!([64, 146, rows, 2 * cap - 1])).unwrap(),
            quote
        );
        let out = call(&bytes, &["5"]);
        assert!(out.status.success());
        assert_eq!(out.stdout, format!("{quote}\n").as_bytes());
        let args = ["5", ticket[2].as_str().unwrap(), &cap.to_string()];
        let out = call(&bytes, &args);
        assert!(out.status.success());
        assert_eq!(hex::encode(out.stdout), plan[4]);
        for bad in [
            ["5", &"01".repeat(32), args[2]],
            ["5", args[1], &(cap - 1).to_string()],
            ["4", args[1], args[2]],
        ] {
            let out = call(&bytes, &bad);
            assert!(!out.status.success());
            assert!(out.stdout.is_empty());
        }
    }
    #[test]
    fn history_join_rejects_truncation_overlap_invalid_scope_and_tail() {
        let mut a = fresh();
        let mut q = req();
        q[7] = json!(0);
        let r = a.request(&q).unwrap();
        let wire = packed(r.clone());
        for n in 0..wire.len() {
            assert!(Program::read(1, &wire[..n]).is_err(), "{n}");
        }
        for n in ["0", "1025", "-1", "01", "+1", "1 "] {
            assert!(join::count(n).is_err());
        }
        for n in [0, 2, 1025] {
            assert!(Program::read(n, &wire[..]).is_err());
        }
        for bytes in [
            [wire.clone(), vec![0]].concat(),
            [vec![b' '; 1025], wire.clone()].concat(),
            format!("{r}\n").into_bytes(),
        ] {
            assert!(Program::read(1, &bytes[..]).is_err());
        }
        for path in [
            "/0",
            "/1",
            "/2/1/3",
            "/2/2/0",
            "/2/2/1",
            "/2/2/3",
            "/2/2/5/0",
            "/2/4",
            "/3/2/2",
            "/3/2/3/2/0/1",
            "/3/3/2",
            "/3/3/3/1",
            "/3/3/3/2",
            "/3/3/3/3/0",
            "/3/3/3/4",
            "/3/3/5",
            "/3/4",
            "/3/5",
            "/4",
        ] {
            let mut bad = r.clone();
            *bad.pointer_mut(path).unwrap() = Value::Null;
            assert!(a.request(&json!([64, 146, [bad], 0])).is_err(), "{path}");
        }
        let mut raw = hex::decode(r[3][3][4].as_str().unwrap()).unwrap();
        for i in [0, 1, 2, 3, 4, 8, 12] {
            raw[i] ^= 1;
            let mut bad = r.clone();
            bad[3][3][4] = json!(hex::encode(&raw));
            assert!(a.request(&json!([64, 146, [bad], 0])).is_err(), "{i}");
            raw[i] ^= 1;
        }
        q[7] = json!(1);
        let other = a.request(&q).unwrap();
        for rows in [[&r, &other], [&other, &r], [&r, &r]] {
            assert!(a.request(&json!([64, 146, rows, 0])).is_err());
        }
    }
    #[test]
    fn history_join_bounds_one_thousand_twenty_four_cuts_without_source_replay() {
        let mut q = req();
        let mut a = fresh();
        let mut tickets = Vec::new();
        let mut input = Vec::new();
        for i in 0..1024 {
            q[7] = json!(i * 256);
            let r = a.request(&q).unwrap();
            tickets.push(r[3][2].clone());
            input.extend(packed(r));
        }
        let ticket = a.request(&json!([64, 117, tickets])).unwrap();
        let expected = a
            .request(&json!([64, 120, ticket, [142, q[6]], 245760]))
            .unwrap();
        let frame = Program::read(1024, &input[..])
            .unwrap()
            .quote(245760)
            .unwrap();
        assert_eq!(frame[2], expected);
        assert!(frame[2][3][4].as_u64().unwrap() < 10300);
    }
}
