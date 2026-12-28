use super::*;

fn sample() -> Result<(Value, Value)> {
    let mut series = vec![];
    for i in 0..2 {
        let rows: Vec<_> = (0..PAIRS)
            .map(|j| [j, j % 2, 2_000_000, 4_000_000, 2000, 4000])
            .collect();
        series.push(json!([input::identity(i)?, 1, rows]));
    }
    Ok((json!([header(), series]), lifecycle::verify(None)?))
}

#[test]
fn both_partitions_must_pass_with_a_real_bound() -> Result<()> {
    let (mut raw, history) = sample()?;
    let route = |a: &Value| -> Result<Value> {
        Ok(replay(a, &history)?.pop().ok_or("sweep_route")?[2].clone())
    };
    let exact = route(&raw)?;
    assert_eq!(exact["selected"], 126);
    for key in ["retry", "promote", "dispatch"] {
        assert_eq!(exact[key], false)
    }
    for key in ["speed_1000x", "memory_1000x"] {
        assert_eq!(exact[key], true)
    }
    raw[1][1][2][30][4] = 2001.into();
    let cost = route(&raw)?;
    assert_eq!(cost["selected"], 126);
    assert_eq!(cost["speed_1000x"], false);
    raw[1][1][2][30][5] = 4121.into();
    let uncertain = route(&raw)?;
    assert_eq!(uncertain["decision"], "holdout");
    assert!(uncertain["selected"].is_null());
    assert_eq!(uncertain["fallback"], "wtn.snapshot");
    raw[1][0][2][15][2] = 1.into();
    assert_eq!(route(&raw)?["decision"], "train");
    Ok(())
}

#[test]
fn evidence_cannot_cross_plans_or_change_a_selector_or_sample_order() -> Result<()> {
    let (raw, history) = sample()?;
    for pointer in [
        "/0/0",
        "/0/2",
        "/0/3",
        "/0/8",
        "/0/9",
        "/1/1/0/0/3",
        "/1/1/0/1",
        "/1/1/0/2/1",
        "/1/1/0/3/0",
        "/1/1/0/4",
        "/1/1/0/5",
        "/1/1/0/6",
        "/1/1/0/7",
        "/1/1/0/8",
        "/1/0/1",
        "/1/1/2/29/1",
        "/1/1/2/15/4",
    ] {
        let mut bad = raw.clone();
        *bad.pointer_mut(pointer).ok_or("test_input")? = 0.into();
        assert!(replay(&bad, &history).is_err(), "{pointer}");
    }
    let mut flip = raw.clone();
    flip[1].as_array_mut().unwrap().swap(0, 1);
    assert!(replay(&flip, &history).is_err());
    assert!(replay(&raw, &Value::Null).is_err());
    let mut short = raw.clone();
    short[1][0][2].as_array_mut().unwrap().pop();
    assert!(replay(&short, &history).is_err());
    Ok(())
}

#[test]
fn both_measured_batches_use_each_snapshot_id_once_and_match_the_wtn_oracle() -> Result<()> {
    use wtn_zyme::book::phase::sweep::{Sweep, seal};
    for i in 0..input::SPECS.len() {
        let job = Input::new(i)?;
        let plan = Sweep::open(&job.frame, &seal(&job.frame)).unwrap();
        let mut states = [0u8; 65536];
        for row in std::str::from_utf8(&job.batch)?.lines() {
            let mut args = row.split_ascii_whitespace();
            let op = args.next().unwrap();
            if op == "deposit" {
                continue;
            }
            let id = args
                .next()
                .unwrap()
                .strip_prefix('c')
                .unwrap()
                .parse::<u16>()?;
            let state = &mut states[usize::from(id)];
            *state = match (op, *state) {
                ("offer", 0) => 1,
                ("cancel", 1) => 2,
                _ => panic!("unexpected transition"),
            };
        }
        let mut seen = [0u64; 1024];
        let output = plan
            .snapshot(0, |id| {
                let id = usize::from(id);
                let bit = 1u64 << (id % 64);
                let word = &mut seen[id / 64];
                assert_eq!(*word & bit, 0, "duplicate snapshot lookup {id}");
                *word |= bit;
                [None, Some("offered"), Some("cancelled")][usize::from(states[id])]
            })
            .unwrap();
        assert!(seen.into_iter().all(|word| word == u64::MAX));
        assert_eq!(output, job.answer);
    }
    Ok(())
}

#[test]
fn oracle_stream_is_exact_without_a_full_expanded_allocation() -> Result<()> {
    for (j, [first, width, step, n]) in input::SPECS.into_iter().enumerate() {
        let t = Input::new(j)?;
        let parts = t.parts();
        assert_eq!(parts.len(), n as usize * 3);
        assert_eq!(t.answer.iter().filter(|b| **b == 10).count(), n as usize);
        for k in [0, 1, n / 2, n - 1] {
            let row = &parts[3 * k as usize..][..3];
            assert_eq!(row[0], b"phase_counts");
            assert_eq!(row[2], b"\n");
            let raw = std::str::from_utf8(row[1])?;
            let mut words = raw.split_ascii_whitespace();
            for id in 0..width {
                assert_eq!(
                    words.next(),
                    Some(format!("c{}", first + k * step + id).as_str())
                )
            }
            assert_eq!(words.next(), None);
        }
        assert!(Input::new(2).is_err());
    }
    Ok(())
}
