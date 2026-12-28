use super::*;

fn set(cost: u64) -> Result<(Vec<Value>, Value, Value)> {
    let mut series = vec![];
    let mut extra = vec![];
    let mut fs = vec![];
    for i in 0..2 {
        let p = Prepared::new(1, i)?;
        let id = identity(&p)?;
        let rows: Vec<_> = (0..PAIRS)
            .map(|j| [j as u64, (j % 2) as u64, 1_000_000, 1_000_000, cost, 2_000])
            .collect();
        let current: Vec<_> = (0..PAIRS).map(|j| [j, j % 2, 1000, 1000]).collect();
        let base = json!([id[0], 1, rows]);
        extra.push(json!([id, hash(&serde_json::to_vec(&base)?), current]));
        fs.push(id[2].clone());
        series.push(base);
    }
    assert_eq!(fs, vec![json!([64, 0]), json!([16, 0])]);
    Ok((series, json!([header(), extra]), lifecycle::verify(None)?))
}

#[test]
fn must_beat_both_routes_on_the_same_ledger() -> Result<()> {
    for (cost, want) in [(500, 112), (2000, 125)] {
        let (base, raw, history) = set(cost)?;
        let pages = replay(&raw, &base, &history)?;
        for k in KEYS {
            let page: Vec<_> = pages.iter().filter(|r| r[0] == k).collect();
            assert!(serde_json::to_vec(&page)?.len() < 3072);
            let route = &page.last().unwrap()[2];
            assert_eq!(route["promote"], false);
            assert_eq!(route["dispatch"], false);
            assert_eq!(route["retry"], false);
            assert_eq!(route["authority"], json!([]));
            assert_eq!(route["fallback"], 112);
            if want == 112 {
                assert!(route["selected"].is_null());
            } else {
                assert_eq!(route["selected"], 125);
            }
            assert_eq!(route["speed_1000x"], want == 125);
            assert_eq!(route["memory_1000x"], want == 125);
        }
        let mut noisy = raw;
        noisy[1][1][2][30][2] = 1031.into();
        let out = replay(&noisy, &base, &history)?;
        let route = &out.last().unwrap()[2];
        assert!(route["selected"].is_null());
        if want == 125 {
            assert_eq!(route["decision"], "holdout");
        }
    }
    Ok(())
}

#[test]
fn no_mixed_partial_or_unbound_trials() -> Result<()> {
    let (mut base, raw, history) = set(3000)?;
    for pointer in ["/0/0", "/0/3", "/1/0/0/2/0", "/1/0/1", "/1/1/2/30/3"] {
        let mut x = raw.clone();
        *x.pointer_mut(pointer).unwrap() = Value::Null;
        assert!(replay(&x, &base, &history).is_err());
    }
    for k in 0..4 {
        let mut x = raw.clone();
        x[1][0][2][1][k] = 0.into();
        assert!(replay(&x, &base, &history).is_err());
    }
    let mut x = raw.clone();
    x[1][1][2].as_array_mut().unwrap().pop();
    assert!(replay(&x, &base, &history).is_err());
    assert!(replay(&raw, &base, &Value::Null).is_err());
    base[0][2][2][5] = 1.into();
    assert!(replay(&raw, &base, &history).is_err());
    Ok(())
}
