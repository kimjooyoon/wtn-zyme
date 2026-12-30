mod commit_forecast {
    use super::*;
    use sha2::{Digest, Sha256};
    use std::io::{BufReader, Read, Write};
    use std::process::{Command, Stdio};
    use wtn_zyme::book::effects::forecast::*;

    fn example() -> (Vec<String>, Value, Vec<u8>) {
        let tag = "bd".repeat(32);
        let post = "41".repeat(32);
        let bytes = b"{\"added\":1}\n{\"day\":1}\n".to_vec();
        let sum = hex::encode(Sha256::digest(&bytes));
        let header = json!([64, 149, 142, tag, post, bytes.len(), sum, false]);
        (vec!["142".into(), tag, post], header, bytes)
    }

    #[test]
    fn forecast_steps_are_linked_read_only_and_the_cli_matches_observed_bytes() {
        let mut agent = fresh();
        let page = all(&mut agent, json!(["show", "wtn-zyme#commit_forecast"]));
        assert_eq!(page[0][0], 2090);
        assert_eq!(page[0][2], "needs_bridge");
        assert_eq!(page[1]["argv"][0], 149);
        assert_eq!(page[1]["authority"], json!([]));
        assert_eq!(page[2]["frame"], 2080);
        assert_eq!(page[3]["store"], false);
        let compare = all(&mut agent, json!(["show", page[1]["compare"]]));
        assert_eq!(compare[0][0], 2091);
        assert_eq!(compare[2]["diff_bits0"].as_array().unwrap().len(), 5);
        assert_eq!(compare[3]["committed"], Value::Null);
        assert_eq!(compare[3]["retry"], false);
        let (args, header, reply) = example();
        for (bytes, mask) in [(reply.as_slice(), 0), (&reply[..4], 24)] {
            let mut c = Command::new(env!("CARGO_BIN_EXE_wtn-zyme"))
                .args(["64", "149"])
                .args(&args)
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .spawn()
                .unwrap();
            let mut input = c.stdin.take().unwrap();
            writeln!(input, "{header}").unwrap();
            input.write_all(bytes).unwrap();
            drop(input);
            let out = c.wait_with_output().unwrap();
            assert!(out.status.success());
            assert_eq!(
                out.stdout,
                format!("{}\n", json!([64, 149, mask == 0, mask, false])).as_bytes()
            );
        }
    }

    #[test]
    fn streaming_match_detects_all_32_difference_sets() {
        let (words, head, reply) = example();
        for mask in 0..32 {
            let mut args = words.clone();
            let mut header = head.clone();
            if mask & 1 != 0 {
                args[0] = "128".into();
            }
            if mask & 2 != 0 {
                args[1] = "5a".repeat(32);
            }
            if mask & 4 != 0 {
                args[2] = "68".repeat(32);
            }
            if mask & 8 != 0 {
                header[5] = json!(reply.len() + 1);
            }
            if mask & 16 != 0 {
                header[6] = json!("19".repeat(32));
            }
            let line = format!("{header}\n");
            for n in [1, 4, 63, 256] {
                let input = BufReader::with_capacity(n, line.as_bytes().chain(reply.as_slice()));
                assert_eq!(
                    compare(&args, input).unwrap(),
                    json!([64, 149, mask == 0, mask, false])
                );
            }
        }
    }

    #[test]
    fn malformed_truncated_or_oversized_forecasts_cannot_attest_a_commit() {
        let (words, head, bytes) = example();
        for (i, value) in [
            (0, json!(63)),
            (1, json!(148)),
            (2, json!(145)),
            (2, json!(398)),
            (3, json!("BE".repeat(32))),
            (4, json!(null)),
            (5, json!(0)),
            (5, json!(MAX_REPLY + 1)),
            (6, json!("bad")),
            (7, json!(true)),
        ] {
            let mut bad = head.clone();
            bad[i] = value;
            assert!(compare(&words, format!("{bad}\n").as_bytes()).is_err());
        }
        let line = format!("{head}\n");
        for n in 0..line.len() {
            assert!(compare(&words, &line.as_bytes()[..n]).is_err());
        }
        assert!(
            compare(
                &words,
                format!("{}{line}", " ".repeat(MAX_HEADER)).as_bytes()
            )
            .is_err()
        );
        for mode in ["149", "0114", "-1", "+142", "142 "] {
            let mut bad = words.clone();
            bad[0] = mode.into();
            assert!(compare(&bad, line.as_bytes()).is_err());
        }
        for n in 0..bytes.len() {
            let input = line.as_bytes().chain(&bytes[..n]);
            assert_eq!(compare(&words, input).unwrap()[3], 24);
        }
        let mut raw = vec![0; MAX_REPLY];
        let mut max = head;
        max[5] = json!(MAX_REPLY);
        max[6] = json!(hex::encode(Sha256::digest(&raw)));
        let line = format!("{max}\n");
        assert_eq!(
            compare(&words, line.as_bytes().chain(raw.as_slice())).unwrap()[2],
            true
        );
        raw.push(0);
        assert_eq!(
            compare(&words, line.as_bytes().chain(raw.as_slice())),
            Err((4, 1))
        );
    }

    #[test]
    fn forecast_separates_state_and_frame_and_limits_state_independently() {
        for (n, cap) in [
            ("1", "0"),
            ("1048577", "0"),
            ("00", "0"),
            ("0", "4194305"),
            ("0", "+1"),
        ] {
            assert!(Forecast::read(n, cap, "142", &b""[..]).is_err());
        }
        for count in [0, 1, MAX_ROWS, MAX_ROWS + 1] {
            let before = "day\n".repeat(count);
            let expected = Sha256::digest(before.as_bytes()).into();
            let mut input = before.as_bytes().chain(&b"frame"[..]);
            let f = Forecast::read(&before.len().to_string(), "0", "114", &mut input).unwrap();
            let mut rest = String::new();
            input.read_to_string(&mut rest).unwrap();
            assert_eq!(rest, "frame");
            let result = f.bind(&expected, "day\n");
            if count > MAX_ROWS {
                assert_eq!(result, Err((18, MAX_ROWS + 1)));
            } else {
                assert_eq!(
                    result.unwrap().as_slice(),
                    Sha256::digest("day\n".repeat(count + 1)).as_slice()
                );
            }
        }
    }
}
