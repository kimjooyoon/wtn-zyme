use super::*;
use crate::{Result, plan::MIN_PAIRS};

fn sample(a: u64, b: u64, c: u64, d: u64) -> Result<Cost> {
    let first = std::array::from_fn::<_, MIN_PAIRS, _>(|i| [i as u64, i as u64 % 2, a, b, c, d]);
    let mut last = first;
    last[MIN_PAIRS - 1][3] += 1;
    Cost::evaluate(&[first, last], "control".to_owned(), true)
}

#[test]
fn exact_thresholds_hold_all_primary_arms_without_credit_for_peer_only() -> Result<()> {
    let mut c = Card {
        arm: [true; 2],
        ..Default::default()
    };
    assert_eq!(c.excluded(), None);
    c.costs.push(("train_split", sample(2000, 2000, 2, 2)?));
    assert_eq!(c.excluded(), None);
    assert_eq!(c.thousand(), [false; 2]);
    c.costs.push(("train", sample(2000, 2000, 2, 2)?));
    assert_eq!(c.excluded(), Some([false; 2]));
    assert_eq!(c.thousand(), [true; 2]);
    c.costs.push(("holdout", sample(1999, 2001, 2, 2)?));
    assert_eq!(c.excluded(), Some([true, false]));
    assert_eq!(c.thousand(), [false, true]);
    c.costs.push(("holdout_128", sample(2000, 1999, 2, 2)?));
    assert_eq!(c.excluded(), Some([true, false]));
    c.arm[0] = false;
    assert_eq!(c.thousand(), [false, false]);
    Ok(())
}

#[test]
fn extremal_witnesses_target_actual_rows_including_late_outliers() -> Result<()> {
    let a =
        std::array::from_fn::<_, MIN_PAIRS, _>(|i| [i as u64, i as u64 % 2, 100000, 1000, 100, 1]);
    let mut b = a;
    b[3][2] = 103000;
    b[8][3] = 1031;
    b[30][4] = 101;
    let cost = Cost::evaluate(&[a, b], "s".into(), true)?;
    let mut rows = vec![];
    cost.witnesses("train", &mut rows);
    assert_eq!(
        rows,
        [
            json!([
                "train",
                "elapsed_ns",
                "excludes_1000x",
                [100000, [0, 0]],
                [101, [1, 30]]
            ]),
            json!([
                "train",
                "peak_B",
                "spread",
                "ref",
                [1000, [0, 0]],
                [1031, [1, 8]]
            ])
        ]
    );
    let mut v = Vec::new();
    cost.witnesses("train_split", &mut v);
    assert_eq!(v.len(), 1);
    assert_eq!(v[0][2], "spread");
    Ok(())
}

#[test]
fn products_do_not_overflow_or_round_near_limit() -> Result<()> {
    let value = u64::MAX / 1000;
    for (n, exclude) in [(value, false), (value + 1, true)] {
        let cost = sample(u64::MAX, 10000, n, u64::MAX)?;
        assert_eq!(cost.excludes(0), exclude);
        assert!(cost.excludes(1));
        assert_eq!(cost.excludes(0), cost.ratio[0] < 1_000_000);
    }
    Ok(())
}

#[test]
fn budgeted_exclusions_have_no_authority_and_no_fabricated_zeros() -> Result<()> {
    let mut index = Index {
        epoch: "e".repeat(64),
        proof: json!([]),
        images: Default::default(),
        series: Default::default(),
    };
    let mut c = Card {
        arm: [true; 2],
        ..Default::default()
    };
    c.costs.push(("trial", sample(1999, 2000, 2, 2)?));
    index.series[0].insert("x".into(), c);
    index.series[0].insert("y".into(), Card::default());
    let keys = ["trial", "resident", "ledger"];
    let rows = index.limits(keys, &[]).unwrap();
    assert_eq!(rows[3], json!(["trial", 2, 1, 0, [1, 0]]));
    assert_eq!(rows[0][2], "no_promotion");
    let read = |args: &[Value]| index.limits(keys, args);
    assert_eq!(
        read(&[json!("trial"), json!("y")]).unwrap()[1][2],
        Value::Null
    );
    for v in [
        json!(["unknown"]),
        json!(["trial", "missing"]),
        json!(["trial", "x", 1]),
    ] {
        assert!(read(v.as_array().unwrap()).is_none());
    }
    let mut g = crate::Graph {
        replica: Some(Box::new(index)),
        ..Default::default()
    };
    g.epoch = "d".repeat(64);
    for key in [
        json!(["replicate", "images"]),
        json!(["replicate", "limits"]),
        json!(["replicate", "limits", "trial", "x"]),
    ] {
        let mut q = json!(["work", key, 256]);
        let expected = g.work_rows(&key).unwrap();
        let mut got = vec![];
        loop {
            let page = g.ask(&q).unwrap();
            assert!(page.to_string().len() < 256);
            got.extend(page[3].as_array().unwrap().iter().cloned());
            if page[2].is_null() {
                break;
            }
            q = json!(["work", key, 256, page[2]]);
            assert!(got.len() < expected.len());
        }
        assert_eq!(got, expected);
    }
    Ok(())
}
