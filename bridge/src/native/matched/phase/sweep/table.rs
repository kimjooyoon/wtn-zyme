use super::*;
use crate::native::matched::check::Scratch;
use serde_json::json;
use sha2::{Digest, Sha256};

#[test]
fn table_bounds_are_for_columns_as_well_as_rows() {
    for day in [0, 1] {
        let mut data =
            "deposit a0 100\noffer c0 a0 10\noffer c3 a0 10\noffer c4 a0 10\ncancel c0 a0\n"
                .to_owned();
        if day == 1 {
            data.push_str("day\n")
        }
        let root = Scratch::new();
        let path = root.0.join("market.deals");
        fs::write(&path, &data).unwrap();
        let pin = hex::encode(Sha256::digest(&data));
        let want=serde_json::to_vec(&json!({"columns":["cancelled","missing","offered"],"day":day,"revision":pin,"rows":[[0,2,4],[0,4,2],[0,2,4]]})).unwrap();
        let build = |cap: usize| {
            let q = json!([
                64,
                135,
                pin,
                [0, 1, 6, 2],
                [[2, 3, 1, -1, 2], [2, 3]],
                cap,
                4096
            ]);
            let r = wtn_zyme::Agent::open(None).unwrap().request(&q).unwrap();
            assert_eq!(r[2][2][1], 30);
            (
                hex::decode(r[5].as_str().unwrap()).unwrap(),
                [
                    r[4].as_str().unwrap().into(),
                    "0".into(),
                    "5".into(),
                    "30".into(),
                    cap.to_string(),
                ],
            )
        };
        let run = |raw: &[u8], grant: &[String]| {
            let mut output = vec![];
            let ok = Host::phase_sweep("135", &root.0, grant, raw, &mut output);
            assert!(ok.is_ok() || output.is_empty());
            ok.map(|_| output)
        };
        let (raw, grant) = build(want.len());
        assert_eq!(run(&raw, &grant).unwrap(), want);
        let (tiny, short) = build(want.len() - 1);
        assert_eq!(run(&tiny, &short).unwrap_err().0, 4);
        assert_eq!(run(&raw, &short).unwrap_err().0, 31);
        assert!(run(&raw[1..], &grant).is_err());
        assert!(run(&raw[..raw.len() - 1], &grant).is_err());
        for (i, x) in [(1, "1"), (2, "4"), (3, "29"), (4, "1")] {
            let mut bad = grant.clone();
            bad[i] = x.into();
            assert_eq!(run(&raw, &bad).unwrap_err().0, 18);
        }
        assert_eq!(fs::read(&path).unwrap(), data.as_bytes());
        fs::write(&path, format!("{data}day\n")).unwrap();
        assert_eq!(run(&raw, &grant).unwrap_err().0, 19);
    }
}
