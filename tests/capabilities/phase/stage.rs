mod staged_snapshot {
    use super::*;
    use sha2::{Digest, Sha256};
    use std::io::{BufRead, BufReader, Read, Write};
    use wtn_zyme::book::fused::snapshot::{native, stage};

    struct Case {
        request: Value,
        quote: Value,
        read: Value,
        write: Value,
        recovery: Vec<u8>,
        frame: Vec<u8>,
    }

    #[test]
    fn snapshot_stage_carries_separate_host_approvals_and_measured_routes() {
        let mut a = fresh();
        let table: Value =
            serde_json::from_str(include_str!("../../../bridge/protocol.json")).unwrap();
        let spec = &table["matched"]["event_stage"];
        let stage = all(&mut a, json!(["show", "snapshot_stage"]));
        let costs = all(&mut a, json!(["show", stage[2]["costs"]]));
        assert_eq!(stage[1]["argv"], json!([64, 144]));
        assert_eq!(stage[1]["read"][0], 120);
        assert_eq!(stage[1]["write"][0], 142);
        assert_eq!(stage[1]["authority"], json!([]));
        assert_eq!(stage[1]["retry"], false);
        assert_eq!(costs[1]["probe"], json!([13, 110]));
        assert_eq!(spec["stage"], json!(&stage[1..3]));
        assert_eq!(spec["costs"], json!(&costs[1..3]));
        let host = all(&mut a, json!(["show", "wtn_snapshot_session"]));
        let session = all(&mut a, json!(["show", host[1]["costs"]]));
        assert_eq!(host[0][2], "needs_bridge");
        assert_eq!(host[1]["argv"][0], 145);
        assert_eq!(host[1]["stdin"], 1960);
        assert_eq!(host[2]["retry"], false);
        assert_eq!(session[1]["probe"], json!([13, 111]));
        let spec = &table["matched"]["event_session"];
        assert_eq!(spec["host"], json!(&host[1..3]));
        assert_eq!(spec["costs"], json!(&session[1..3]));
    }
    fn sample() -> Value {
        all(&mut fresh(), json!(["show", "snapshot_prepare"]))[2]["example"].clone()
    }

    impl Case {
        fn new(request: Value) -> Self {
            let quote = fresh().request(&request).unwrap();
            let draft = &quote[2];
            let ticket = &quote[3][3];
            let read = json!([120, ticket[2], ticket[3][4]]);
            let emit = |mode: &str, grant: &Value, mut req: Value| {
                let mut buf = Vec::new();
                let text = req[6].take();
                let input = format!("{req}\n{}", text.as_str().unwrap());
                native(
                    mode,
                    &[grant[1].as_str().unwrap().to_owned(), grant[2].to_string()],
                    input.as_bytes(),
                    &mut buf,
                )
                .unwrap();
                assert_eq!(buf.len() as u64, grant[2]);
                buf
            };
            let recovery = emit("143", &read, request.clone());
            let write = json!([
                142,
                draft[1][3],
                draft[2][4],
                ticket[2],
                hex::encode(Sha256::digest(&recovery))
            ]);
            let mut commit = request.clone();
            commit.as_array_mut().unwrap().truncate(8);
            commit[1] = json!(142);
            commit[7] = json!(0);
            let frame = emit("142", &write, commit);
            Self {
                request,
                quote,
                read,
                write,
                recovery,
                frame,
            }
        }
        fn input(&self) -> String {
            let mut req = self.request.clone();
            let raw = req[6].take();
            let raw = raw.as_str().unwrap();
            req[6] = json!(raw.len());
            format!("{req}\n{raw}")
        }
        fn approve(&self) -> String {
            format!("{}\n{}\n", self.read, self.write)
        }
        fn quote(&self) -> Vec<u8> {
            format!("{}\n", self.quote).into_bytes()
        }
        fn bytes(&self) -> Vec<u8> {
            [&self.quote()[..], &self.recovery, &self.frame].concat()
        }
    }

    fn run(input: &str, k: usize, ok: bool) -> Vec<u8> {
        let mut out = vec![];
        let result = stage::serve(BufReader::with_capacity(k, input.as_bytes()), &mut out);
        assert_eq!(result.is_ok(), ok, "{result:?}");
        out
    }

    #[test]
    fn snapshot_stage_foreign_and_partial_grants_hold_at_the_last_flushed_prefix() {
        let x = Case::new(sample());
        let prefix = x.input();
        let saved = [&x.quote()[..], &x.recovery].concat();
        let last = format!("{prefix}{}\n", x.read);
        for g in [&x.read, &x.write] {
            for i in 0..g.as_array().unwrap().len() {
                let mut bad = g.clone();
                bad[i] = if i == 2 {
                    json!(g[i].as_u64().unwrap() - 1)
                } else if i == 0 {
                    json!(1)
                } else {
                    json!("de".repeat(32))
                };
                if g[0] == 120 {
                    assert_eq!(
                        run(&format!("{prefix}{bad}\n{}\n", x.write), 1, false),
                        x.quote()
                    );
                } else {
                    assert_eq!(run(&format!("{last}{bad}\n"), 1, false), saved);
                }
            }
        }
        for suffix in [
            "",
            "[]",
            "[]\n",
            &"a".repeat(257),
            &format!("{}\n", x.write),
        ] {
            assert_eq!(run(&format!("{prefix}{suffix}"), 7, false), x.quote());
        }
        for suffix in [
            "",
            "[]",
            "[]\n",
            &x.write.to_string(),
            &format!("{}\n \n", x.write),
            &x.approve(),
            &format!("{}\n{}\n", x.write, x.write),
        ] {
            assert_eq!(run(&format!("{last}{suffix}"), 7, false), saved);
        }
        for bad in [
            "phases c1\nphase_runs c2\n",
            "phases c0\nphases c0\n",
            "phases c0\nphase_counts c0\n",
            "phase_counts c00\n",
            "phase_counts c1 c2\nphase_runs c1\n",
            "phase_counts c1\nphase_runs c1 c2\n",
            "phase_counts c1 c2\nphase_runs c1 c02\n",
            "phase_counts c1 c2\nphase_runs c1 c3\n",
            "phases c65536\n",
            "phases c0\nphases c9",
            "phases c0\r\n",
            "phase_runs c1",
            "phases  c0\n",
            "",
            "phase_counts c0\nextra\n",
        ] {
            let mut header = x.request.clone();
            header[6] = json!(bad.len());
            let input = format!("{header}\n{bad}{}", x.approve());
            assert!(run(&input, 2, false).is_empty());
            assert!(run(&input, input.len(), false).is_empty());
        }
        for (i, v) in [
            (0, json!(63)),
            (1, json!(142)),
            (6, json!(0)),
            (6, json!(999999)),
            (6, json!(null)),
            (7, json!(67108864)),
            (8, json!("00".repeat(32))),
            (9, json!(1)),
        ] {
            let mut bad = x.request.clone();
            bad[i] = v;
            assert!(run(&format!("{bad}\n{}", x.approve()), 7, false).is_empty());
        }
    }

    #[test]
    fn snapshot_stage_full_width_duplicate_order_and_all_masks_match_three_releases() {
        for ids in [
            " c6 c6 c6 c6 c6 c6".to_owned(),
            " c65535 c1 c1 c0".to_owned(),
            " c65432 c12345 c987 c52 c0 c0 c2 c12 c22".repeat(113),
            " c65535 c0".repeat(16384),
            " c65535".repeat(32768),
        ] {
            for mask in 1..=7 {
                let mut query = sample();
                let text: String = wtn_zyme::book::phase::QUERIES
                    .iter()
                    .enumerate()
                    .filter(|(i, _)| mask & (1 << i) != 0)
                    .map(|(_, name)| format!("{name}{ids}\n"))
                    .collect();
                query[6] = json!(text);
                let x = Case::new(query);
                let all = x.input() + &x.approve();
                assert_eq!(run(&all, 257, true), x.bytes());
                let mut out = vec![];
                stage::serve(all.as_bytes(), &mut out).unwrap();
                assert_eq!(out, x.bytes());
                if ids.len() < 30 {
                    assert_eq!(
                        run(&format!("{}\n{}", x.request, x.approve()), 1, true),
                        x.bytes()
                    );
                    for k in [1, 2, 9, 16, 64] {
                        assert_eq!(run(&all, k, true), x.bytes())
                    }
                }
            }
        }
    }

    #[test]
    fn snapshot_stage_binary_flushes_before_each_host_decision() {
        use std::process::{Command, Stdio};
        let x = Case::new(sample());
        let mut proc = Command::new(env!("CARGO_BIN_EXE_wtn-zyme"))
            .args(["64", "144"])
            .env_clear()
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let mut send = proc.stdin.take().unwrap();
        let mut bytes = BufReader::new(proc.stdout.take().unwrap());
        send.write_all(x.input().as_bytes()).unwrap();
        let mut line = vec![];
        bytes.read_until(10, &mut line).unwrap();
        assert_eq!(line, x.quote());
        writeln!(send, "{}", x.read).unwrap();
        let mut reply = vec![0; x.recovery.len()];
        bytes.read_exact(&mut reply).unwrap();
        assert_eq!(reply, x.recovery);
        writeln!(send, "{}", x.write).unwrap();
        drop(send);
        let mut frame = vec![];
        bytes.read_to_end(&mut frame).unwrap();
        assert!(proc.wait().unwrap().success());
        assert_eq!(frame, x.frame);
    }
}
