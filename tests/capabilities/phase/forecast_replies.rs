mod forecast_replies {
    use super::*;
    use sha2::{Digest, Sha256};
    use std::{
        io::Write,
        process::{Command, Stdio},
    };
    use wtn_zyme::book::fused::history::reconcile::page;

    #[test]
    fn discover_read_then_replay_with_no_authority() {
        let mut a = fresh();
        let range = all(&mut a, json!(["show", "wtn-zyme#forecast_range"]));
        assert_eq!(range[0][0], 2120);
        assert_eq!(
            range[1]["argv"],
            json!([
                64,
                153,
                "count",
                "records_sha256",
                "key117",
                "head",
                "from_B",
                "limit_B"
            ])
        );
        assert_eq!(range[1]["grant"], false);
        assert_eq!(range[2]["max_B"], 256);
        let read = all(&mut a, json!(["show", range[1]["next"]]));
        assert_eq!(read[0][0], 2121);
        assert_eq!(read[1]["input"], 2120);
        assert_eq!(read[1]["argv"][11], "reads|24");
        assert_eq!(read[2]["content_bit"], 16);
        assert_eq!(read[4]["all_records_checked"], true);
        assert_eq!(read[5]["settled"], Value::Null);
        assert_eq!(read[5]["wire_observed"], false);
        assert_eq!(read[6]["measure"], json!([13, 153, "n"]));
        assert_eq!(read[7]["replay"][7], "forecast-replies.json");
        for v in [&range, &read] {
            assert_eq!(v[1]["authority"], json!([]));
            assert_eq!(v[1]["dispatch"], false);
        }
    }

    fn records(widths: &[u32]) -> Vec<u8> {
        let mut v = vec![];
        for size in widths {
            v.extend([151, 1, 114]);
            v.extend([2; 96]);
            v.extend(size.to_le_bytes());
            v.extend([3; 32]);
        }
        v
    }

    fn args(v: &[u8], from: &str, limit: &str) -> [String; 6] {
        [
            (v.len() / 135).to_string(),
            hex::encode(Sha256::digest(v)),
            "14".repeat(32),
            "15".repeat(32),
            from.into(),
            limit.into(),
        ]
    }

    #[test]
    fn every_boundary_is_zero_based_and_limit_bound() {
        let v = records(&[1, 4, 2, 5, 1]);
        let mut tokens = std::collections::BTreeSet::new();
        let places = [
            (0, 0),
            (1, 0),
            (1, 1),
            (1, 2),
            (1, 3),
            (2, 0),
            (2, 1),
            (3, 0),
            (3, 1),
            (3, 2),
            (3, 3),
            (3, 4),
            (4, 0),
        ];
        for start in 0..places.len() {
            for limit in 1..=16 {
                let request = args(&v, &start.to_string(), &limit.to_string());
                let q = page::quote(&request, &v[..]).unwrap();
                let end = (start + limit).min(places.len());
                assert!(tokens.insert(q[2].as_str().unwrap().to_owned()));
                assert_eq!(
                    q,
                    json!([
                        64,
                        153,
                        q[2],
                        start,
                        end,
                        places[start],
                        places[end - 1].0,
                        places.len(),
                        (end < places.len()).then_some(end),
                        false
                    ])
                );
            }
        }
        let mut v = records(&[4096; 1024]);
        let mut req = args(&v, "4194303", "4194304");
        let q = page::quote(&req, &v[..]).unwrap();
        assert_eq!(q[5], json!([1023, 4095]));
        assert_eq!(q[8], Value::Null);
        assert!(serde_json::to_vec(&q).unwrap().len() < 256);
        for i in [2, 3] {
            req[i] = "16".repeat(32);
            assert_ne!(page::quote(&req, &v[..]).unwrap()[2], q[2]);
            req = args(&v, "4194303", "4194304");
        }
        v[99] = 1;
        assert!(page::quote(&args(&v, "0", "1"), &v[..]).is_err());
    }

    #[test]
    fn binary_quote_denies_noncanonical_or_incomplete_input() {
        let run = |argv: [String; 6], data: &[u8], ok: bool| {
            let mut child = Command::new(env!("CARGO_BIN_EXE_wtn-zyme"))
                .args(["64", "153"])
                .args(&argv)
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .spawn()
                .unwrap();
            let _ = child.stdin.take().unwrap().write_all(data);
            let out = child.wait_with_output().unwrap();
            assert_eq!(out.status.success(), ok);
            if ok {
                assert!(out.stdout.len() <= 256);
                assert_eq!(
                    serde_json::from_slice::<Value>(&out.stdout).unwrap(),
                    page::quote(&argv, data).unwrap()
                );
            } else {
                assert!(out.stdout.is_empty());
            }
        };
        let mut v = records(&[4, 1, 3]);
        let cmd = args(&v, "3", "3");
        run(cmd.clone(), &v, true);
        run(cmd.clone(), &v[..v.len() - 1], false);
        run(cmd.clone(), &[&v[..], &[0]].concat(), false);
        for (i, s) in [
            (0, "03"),
            (0, "0"),
            (0, "1025"),
            (4, "00"),
            (4, "+1"),
            (4, "8"),
            (5, "0"),
            (5, "4194305"),
        ] {
            let mut bad = cmd.clone();
            bad[i] = s.into();
            run(bad, &v, false);
        }
        v[128] ^= 1;
        run(cmd, &v, false);
        v[138] ^= 1;
        run(args(&v, "0", "1"), &v, false);
    }
}
