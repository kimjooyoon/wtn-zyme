mod forecast_chain {
    use super::*;
    use sha2::{Digest, Sha256};
    use std::{
        io::Write,
        process::{Command, Stdio},
    };

    #[test]
    fn graph_routes_are_static_and_separate_from_host_approval() {
        let mut agent = fresh();
        let shape = all(&mut agent, json!(["show", "wtn-zyme#forecast_limits"]));
        assert_eq!(shape[0][0], 2110);
        assert_eq!(
            shape[1]["argv"],
            json!([64, 152, "count", "key117", "bytes"])
        );
        assert_eq!(shape[1]["grant"], false);
        assert_eq!(shape[4]["independent_approval_required"], true);
        let seq = all(&mut agent, json!(["show", shape[1]["next"]]));
        assert_eq!(seq[0][0], 2111);
        assert_eq!(seq[1]["argv"][0], 152);
        assert_eq!(seq[1]["input"], 2110);
        assert_eq!(seq[1]["next"], 2101);
        assert_eq!(seq[2]["stdin"], shape[1]["stdin"]);
        assert_eq!(seq[3]["max_cap"], 4194304);
        assert_eq!(seq[4]["resume"], 2102);
        assert_eq!(seq[5]["measure"], json!([13, 152, "n"]));
        assert_eq!(seq[6]["replay"][7], "forecast-chain.json");
        for v in [&seq, &shape] {
            assert_eq!(v[1]["dispatch"], false);
            assert_eq!(v[1]["authority"], json!([]));
        }
    }

    fn hash(b: &[u8]) -> String {
        hex::encode(Sha256::digest(b))
    }

    #[test]
    fn native_preflight_checks_every_prior_binding_but_never_executes_the_grant() {
        let mut agent = fresh();
        let src = json!([2, [[0, 1, [112]], [1, 0], [5, 1, [0, 1]], [5, 17, []]]]);
        let key = agent.request(&json!([45, src])).unwrap();
        let mut base = Vec::new();
        let mut tickets = vec![];
        let rows = json!([[7, 1, 2, 1]]);
        let batch = b"deposit p 30\nday\n";
        for _ in 0..3 {
            let q = json!([64, 114, hash(&base), key[1], src, [30], 7, rows, 0]);
            tickets.push(
                agent
                    .request(&json!([64, 117, base.len(), hash(batch), q]))
                    .unwrap(),
            );
            base.extend(batch);
        }
        let ticket = agent.request(&json!([64, 117, tickets])).unwrap();
        let plan = agent
            .request(&json!([64, 120, ticket, [7, rows], 4096]))
            .unwrap();
        let frame = hex::decode(plan[4].as_str().unwrap()).unwrap();
        let input = [&base[..], &frame].concat();
        let id = ticket[2].as_str().unwrap();
        let call = |n: &str, key: &str, data: &[u8], good: bool| {
            let mut child = Command::new(env!("CARGO_BIN_EXE_wtn-zyme"))
                .args(["64", "152", n, key, &base.len().to_string()])
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .spawn()
                .unwrap();
            child.stdin.take().unwrap().write_all(data).unwrap();
            let out = child.wait_with_output().unwrap();
            assert_eq!(out.status.success(), good);
            if !good {
                assert!(out.stdout.is_empty());
                return;
            }
            assert!(out.stdout.len() <= 256);
            let value: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
            assert_eq!(
                value,
                json!([
                    64,
                    152,
                    3,
                    id,
                    hash(&base),
                    base.len(),
                    131074,
                    6,
                    15,
                    7,
                    8,
                    plan[3][1],
                    405,
                    false
                ])
            );
        };
        call("3", id, &input, true);
        for n in ["03", "2", "4", "1025", "0"] {
            call(n, id, &input, false);
        }
        call("3", &"00".repeat(32), &input, false);
        for i in 0..3 {
            let mut bad = input.clone();
            bad[i * batch.len() + 10] = b'4';
            call("3", id, &bad, false);
        }
    }
}
