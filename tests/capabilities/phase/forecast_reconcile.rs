mod forecast_reconcile {
    use super::*;
    use sha2::{Digest, Sha256};
    use std::io::Write;
    use std::process::{Command, Stdio};
    use wtn_zyme::book::effects::forecast::{MAX_REPLY, RECORD_BYTES};
    use wtn_zyme::book::fused::history::reconcile::{MAX_REPORT, pin};

    fn row(op: u8, image: u8, bytes: u32) -> [u8; RECORD_BYTES] {
        let mut r = [11; RECORD_BYTES];
        r[..3].copy_from_slice(&[151, 1, op]);
        r[3..35].fill(image);
        r[99..103].copy_from_slice(&bytes.to_le_bytes());
        r
    }

    #[test]
    fn pin_only_accepts_exact_same_evaluator_ordered_records() {
        let a = row(131, 44, 1);
        let b = row(142, 44, MAX_REPLY as u32);
        let both = [a, b].concat();
        let accepted = pin("2", &both[..]).unwrap();
        assert_eq!(
            accepted,
            json!([
                64,
                151,
                2,
                hex::encode(Sha256::digest(&both)),
                "2c".repeat(32),
                false
            ])
        );
        assert_ne!(accepted[3], pin("2", &[b, a].concat()[..]).unwrap()[3]);
        for i in 0..both.len() {
            assert!(pin("2", &both[..i]).is_err(), "{i}");
        }
        for n in ["1", "02", "+2", "0", "1025", "2 "] {
            assert!(pin(n, &both[..]).is_err());
        }
        for i in [0, 1, 3, 34] {
            let mut damaged = both.clone();
            damaged[i] ^= 1;
            assert!(pin("2", &damaged[..]).is_err());
        }
        for bad in [
            row(150, 1, 1),
            row(114, 0, 1),
            row(114, 1, 0),
            row(128, 1, MAX_REPLY as u32 + 1),
        ] {
            assert!(pin("1", &bad[..]).is_err());
        }
        let limit = a.repeat(1024);
        assert_eq!(pin("1024", &limit[..]).unwrap()[2], 1024);
        assert!(pin("1024", &[limit, vec![10]].concat()[..]).is_err());
    }

    #[test]
    fn agent_finds_the_record_and_pins_it_for_read_only_resume() {
        let mut agent = fresh();
        let record = all(&mut agent, json!(["show", "wtn-zyme#forecast_record"]));
        assert_eq!(record[0][0], 2100);
        assert_eq!(record[1]["record_B"], RECORD_BYTES);
        assert_eq!(record[1]["argv"][0], 151);
        let seal = all(&mut agent, json!(["show", record[1]["next"]]));
        assert_eq!(seal[0][0], 2101);
        assert_eq!(seal[1]["argv"], json!([64, 151, "count"]));
        let inspect = all(&mut agent, json!(["show", seal[1]["next"]]));
        assert_eq!(inspect[0][0], 2102);
        assert_eq!(inspect[1]["argv"][0], 150);
        assert_eq!(inspect[2]["max_B"], MAX_REPORT);
        assert_eq!(inspect[3]["receipt_bit"], 8);
        assert_eq!(inspect[4]["wire_observed"], false);
        assert!(inspect[4]["settled"].is_null());
        assert_eq!(inspect[4]["retry"], false);
        let raw = [row(114, 47, 200), row(136, 47, 400)].concat();
        for n in ["2", "1"] {
            let mut child = Command::new(env!("CARGO_BIN_EXE_wtn-zyme"))
                .args(["64", "151", n])
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .spawn()
                .unwrap();
            child.stdin.take().unwrap().write_all(&raw).unwrap();
            let reply = child.wait_with_output().unwrap();
            assert_eq!(reply.status.success(), n == "2");
            if n == "2" {
                assert_eq!(
                    reply.stdout,
                    format!("{}\n", pin(n, &raw[..]).unwrap()).as_bytes()
                );
            }
        }
    }
}
