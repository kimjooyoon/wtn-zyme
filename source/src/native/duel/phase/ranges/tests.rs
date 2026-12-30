use super::*;

fn data() -> Result<(Value, Vec<Value>)> {
    let mut full = vec![Value::Null; 2];
    let mut extra = vec![];
    for (i, _) in cases() {
        let p = Prepared::new(1 << (i / 2), i % 2)?;
        let rows: Vec<_> = (0..PAIRS)
            .map(|k| [k, k % 2, 2_000_000, 2_000_000, 2000, 2000])
            .collect();
        let base = json!([hash(&serde_json::to_vec(&p.id)?), 100, rows]);
        let points = (0..PAIRS as u64).map(|k| [k, k % 2, 2000, 2000]).collect();
        extra.push(record(&p, &base, points)?);
        full.push(base);
    }
    Ok((json!([header(), extra]), full))
}

#[test]
fn two_matched_routes_share_the_same_wtn_cost_without_extra_timing() -> Result<()> {
    let (mut raw, base) = data()?;
    let routes = |r: &Value| -> Result<Vec<Value>> {
        let mut routes = vec![];
        for row in replay(r, &base)? {
            assert!(serde_json::to_vec(&row)?.len() < 512);
            if row[0] == WTN && row[2] == "route" {
                assert_eq!(row[3]["dispatch"], false);
                assert_eq!(row[3]["promote"], false);
                assert_eq!(row[3]["retry"], false);
                assert_eq!(row[3]["authority"], json!([]));
                routes.push(row[3].clone());
            }
        }
        assert_eq!(routes.len(), 2);
        Ok(routes)
    };
    for r in routes(&raw)? {
        assert_eq!(r["selected"], Value::Null);
        assert_eq!(r["fallback"], 112);
        assert_eq!(r["speed_1000x"], false);
    }
    for row in raw[1].as_array_mut().unwrap() {
        for s in row[2].as_array_mut().unwrap() {
            s[2] = 1000.into();
            s[3] = 1000.into();
        }
    }
    for r in routes(&raw)? {
        assert_eq!(r["selected"], 125);
        assert_eq!(r["speed_1000x"], true);
        assert_eq!(r["memory_1000x"], true);
    }
    raw[1][3][2][30][3] = 1031.into();
    let decisions = routes(&raw)?;
    assert_eq!(decisions[0]["selected"], 125);
    assert_eq!(decisions[1]["selected"], Value::Null);
    assert_eq!(decisions[1]["decision"], "holdout");
    assert_eq!(decisions[1]["memory_1000x"], false);
    Ok(())
}

#[test]
fn proofs_order_samples_and_compiler_receipt_cannot_be_reassigned() -> Result<()> {
    let (raw, mut series) = data()?;
    for path in [
        "/0/0",
        "/0/1",
        "/0/2",
        "/0/6",
        "/1/1/0/1",
        "/1/0/0/3",
        "/1/2/0/5",
        "/1/3/0/6",
        "/1/2/1",
        "/1/0/2/29/1",
        "/1/3/2/0/3",
    ] {
        let mut bad = raw.clone();
        *bad.pointer_mut(path).unwrap() = json!(0);
        assert!(replay(&bad, &series).is_err(), "{path}");
    }
    let mut mixed = raw.clone();
    mixed[1].as_array_mut().unwrap().swap(0, 2);
    assert!(replay(&mixed, &series).is_err());
    mixed[1].as_array_mut().unwrap().pop();
    assert!(replay(&mixed, &series).is_err());
    series[5][2][30][2] = 3000.into();
    assert!(replay(&raw, &series).is_err());
    Ok(())
}
