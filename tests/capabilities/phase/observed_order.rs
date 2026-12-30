mod observed_order {
    use super::*;
    use sha2::{Digest, Sha256};
    use std::io::{self, BufReader, Read};
    use wtn_zyme::book::fused::history::{
        OUTPUT,
        reconcile::{observe, pin},
    };

    fn data(rows: &[&[u8]]) -> Vec<u8> {
        let mut buf = Vec::new();
        for (i, row) in rows.iter().enumerate() {
            buf.extend([151, 1, [114, 128, 131, 136, 142][i % 5]]);
            buf.extend([0xab; 32]);
            buf.extend([i as u8; 32]);
            buf.extend([(i + 1) as u8; 32]);
            buf.extend((row.len() as u32).to_le_bytes());
            buf.extend(Sha256::digest(row));
        }
        buf
    }

    fn args(records: &[u8]) -> [String; 4] {
        let n = records.len() / 135;
        [
            n.to_string(),
            hex::encode(Sha256::digest(records)),
            "ab".repeat(32),
            hex::encode([n as u8; 32]),
        ]
    }

    fn probe(
        records: &[u8],
        body: &[u8],
        status: usize,
        matched: usize,
        verified: usize,
        total: usize,
    ) {
        let a = args(records);
        let next = [None, Some(2120), Some(2102), Some(2102)][status];
        let expected = json!([
            64,
            155,
            a[1],
            status,
            matched,
            verified,
            body.len(),
            total,
            next,
            false
        ]);
        assert!(expected.to_string().len() < observe::MAX_REPORT);
        let bytes = [records, body].concat();
        for size in [1, 7, 135, 271, 8192] {
            let input = BufReader::with_capacity(size, &bytes[..]);
            assert_eq!(observe::check(&a, input), Ok(expected.clone()));
        }
    }

    #[test]
    fn every_cut_and_each_changed_byte_stops_at_first_untrusted_record() {
        let rows: [&[u8]; 5] = [b"ack\n{}", b"\0", b"\xc3\xa9\n", b"1234", b"\xff\x80"];
        let records = data(&rows);
        let mut body = rows.concat();
        let n = body.len();
        let mut v = 0;
        for (i, row) in rows.iter().enumerate() {
            for pos in v..v + row.len() {
                probe(&records, &body[..pos], 1, i, v, n);
                body[pos] ^= 1;
                probe(&records, &body, 2, i, v, n);
                probe(&records, &body[..v + row.len()], 2, i, v, n);
                if pos + 1 < v + row.len() {
                    probe(&records, &body[..pos + 1], 1, i, v, n);
                }
                body.push(7);
                probe(&records, &body, 2, i, v, n);
                body.pop();
                body[pos] ^= 1;
            }
            v += row.len();
        }
        probe(&records, &body, 0, 5, n, n);
        body.push(7);
        probe(&records, &body, 3, 5, n, n);
    }

    #[test]
    fn observe_has_no_authority_or_side_effect() {
        let mut a = fresh();
        let shown = all(&mut a, json!(["show", "wtn-zyme#observed_order"]));
        assert_eq!(shown[0][0], 2150);
        assert_eq!(
            shown[1]["argv"],
            json!([
                64,
                155,
                "count",
                "records_sha256",
                "bridge_sha256",
                "last_post_sha256"
            ])
        );
        assert_eq!(shown[1]["authority"], json!([]));
        assert_eq!(shown[1]["dispatch"], false);
        assert_eq!(shown[1]["retry"], false);
        assert_eq!(shown[2]["max_B"], 128);
        assert_eq!(shown[3]["record_B"], 135);
        assert_eq!(shown[5]["short"][0], 2120);
        assert_eq!(shown[5]["changed_or_trailing"][0], 2102);
        assert!(shown[6]["settled"].is_null());
        assert_eq!(shown[6]["scope"], "supplied_bytes_only");
        let records = data(&[b"one", b"two"]);
        let a = args(&records);
        for (bytes, status, matched, offset) in [
            ("onetwo", 0, 2, 6),
            ("onetw", 1, 1, 3),
            ("twoone", 2, 0, 0),
            ("onetwo\n", 3, 2, 6),
        ] {
            let input = [&records[..], bytes.as_bytes()].concat();
            let answer = observe::check(&a, &input[..]);
            let row = answer.as_ref().unwrap();
            assert_eq!(
                (row[3].as_u64(), row[4].as_u64(), row[5].as_u64()),
                (Some(status), Some(matched), Some(offset))
            );
            forecast_probe("155", &a.each_ref().map(String::as_str), &input, &answer);
        }
        let bad = observe::check(&a, &records[..269]);
        assert_eq!(bad, Err((25, 1)));
        forecast_probe(
            "155",
            &a.each_ref().map(String::as_str),
            &records[..269],
            &bad,
        );
    }

    #[test]
    fn all_saved_pins_and_exact_record_format_required() {
        let records = data(&[b"a", b"bb"]);
        let args = args(&records);
        assert!(observe::check(&args[..3], &records[..]).is_err());
        for n in ["0", "01", "2 ", "1025", "-1", "3", "1"] {
            let mut a = args.clone();
            a[0] = n.into();
            assert!(observe::check(&a, &records[..]).is_err());
        }
        for i in 1..4 {
            let mut a = args.clone();
            a[i] = "ba".repeat(32);
            assert_eq!(observe::check(&a, &records[..]), Err((31, i - 1)));
            a[i] = "FA".repeat(32);
            assert!(observe::check(&a, &records[..]).is_err());
        }
        for (i, b) in [(0, 0), (1, 2), (2, 127), (138, 99), (99, 0), (101, 255)] {
            let mut m = records.clone();
            m[i] = b;
            let mut a = args.clone();
            a[1] = hex::encode(Sha256::digest(&m));
            assert!(observe::check(&a, &m[..]).is_err());
            assert!(pin("2", &m[..]).is_err());
        }
        let zeros = data(&[b""]);
        assert!(observe::check(&self::args(&zeros), &zeros[..]).is_err());
    }

    #[test]
    fn maximum_count_and_maximum_bytes_fail_closed_on_overflow_or_read_fault() {
        let row = [7u8; 4096];
        let records = data(&[&row[..]; 1024]);
        let a = args(&records);
        assert_eq!(
            pin("1024", &records[..]).unwrap(),
            json!([64, 151, 1024, a[1], a[2], false])
        );
        let more = [&records[..], &[0]].concat();
        assert!(pin("1024", &more[..]).is_err());
        let expected = observe::Expected::read(
            1024,
            Sha256::digest(&records).into(),
            [0xab; 32],
            [0; 32],
            &mut &records[..],
        )
        .unwrap();
        let mut exact = expected.begin();
        let mut over = expected.begin();
        for _ in 0..1024 {
            exact.push(&row).unwrap();
            over.push(&row).unwrap();
        }
        let report = exact.finish().unwrap();
        assert_eq!(
            report,
            json!([64, 155, a[1], 0, 1024, OUTPUT, OUTPUT, OUTPUT, null, false])
        );
        assert!(report.to_string().len() < 128);
        assert!(over.push(&[1]).is_err());
        assert!(over.finish().is_err());
        let mut excessive = records.clone();
        excessive[99] = 1;
        assert_eq!(
            observe::check(&args(&excessive), &excessive[..]),
            Err((4, 1023))
        );
        struct Fault;
        impl Read for Fault {
            fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
                Err(io::Error::other("fault"))
            }
        }
        let input = BufReader::new(records.as_slice().chain(Fault));
        assert_eq!(observe::check(&a, input), Err((11, 1)));
    }
}
