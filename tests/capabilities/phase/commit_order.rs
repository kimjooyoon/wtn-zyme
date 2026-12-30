mod commit_order {
    use super::*;
    use sha2::{Digest, Sha256};
    use wtn_zyme::book::fused::history::sequence::Sequence;

    #[test]
    fn discovery_separates_preparation_write_and_uncertain_read() {
        let mut a = fresh();
        let q = all(&mut a, json!(["show", "wtn-zyme#commit_order"]));
        assert_eq!(q[0][0], 2130);
        assert_eq!(
            q[1]["argv"],
            json!([64, 154, "count", "key117", "bytes", "records_sha256"])
        );
        assert_eq!(q[1]["grant"], false);
        assert_eq!(q[4]["forecast_is_approval"], false);
        let w = all(&mut a, json!(["show", q[1]["next"]]));
        assert_eq!(w[0][0], 2131);
        assert_eq!(w[0][2], "needs_bridge");
        assert_eq!(w[1]["argv"][2], "host_approved_154");
        assert_eq!(w[1]["argv"][3], "host_approved_writes_sha256");
        assert_eq!(w[2]["mode"], 3);
        assert_eq!(w[3]["atomic"], "per_commit");
        assert_eq!(w[4]["retry"], false);
        assert_eq!(w[4]["observe"], 117);
        assert_eq!(w[5]["measure"], json!([13, 154, "n"]));
        assert_eq!(w[5]["meter"],"ZYME_METER");
        assert_eq!(w[6]["replay"][7], "forecast-order.json");
        assert_eq!(w[7]["review"], json!(["wtn-zyme-source", 12, 10]));
        assert_eq!(w[7]["meter"],json!(["wait4_child_ns_B","sha256","probe_B"]));
        for row in [&q, &w] {
            assert_eq!(row[1]["authority"], json!([]));
            assert_eq!(row[1]["dispatch"], false);
        }
    }

    pub(super) fn probe(n: &str, key: &str, size: &str, input: &[u8], good: bool) {
        let pin = "35".repeat(32);
        let expected = Sequence::read(n, key, size, input).and_then(|s| s.order_quote(&pin));
        assert_eq!(expected.is_ok(), good);
        forecast_probe("154", &[n, key, size, &pin], input, &expected);
        if let Ok(v) = expected {
            let seq = Sequence::read(n, key, size, input).unwrap();
            let other = seq.order_quote(&"36".repeat(32)).unwrap();
            assert_ne!(v[2], other[2]);
            let (writes, frame) = input.split_at(size.parse().unwrap());
            let before = Sha256::digest([]);
            let delta = Sha256::digest(writes);
            let tag = Sha256::new()
                .chain_update([64, 154, 1, 3, 0])
                .chain_update(hex::decode(key).unwrap())
                .chain_update([0; 4])
                .chain_update(before)
                .chain_update(delta)
                .chain_update(Sha256::digest(frame))
                .chain_update([0x35; 32])
                .finalize();
            assert_eq!(
                v,
                json!([
                    64,
                    154,
                    hex::encode(tag),
                    hex::encode(delta),
                    hex::encode(before),
                    0,
                    writes.len(),
                    3,
                    false
                ])
            );
            assert!(seq.order_quote("35").is_err());
        }
    }
}
