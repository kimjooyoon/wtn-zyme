use super::{
    Graph, Result, Value, bind,
    cards::Card,
    json, mode,
    plan::{self, MIN_PAIRS},
    score::{self, Cost},
};
use crate::native::duel;
type Run = [[u64; 6]; MIN_PAIRS];
fn run(before: u64, after: u64) -> Run {
    std::array::from_fn(|i| [i as u64, (i % 2) as u64, before, 4096, after, 2048])
}
#[test]
fn combine_distinct_runs_without_dropping_any_extreme() -> Result<()> {
    let a = run(1000, 900);
    let b = run(1030, 905);
    let m = Cost::evaluate(&[a, b], "s".into(), true)?;
    assert!(m.reason.is_none());
    assert_eq!(m.bounds[0].stats, [1000, 1000, 1030, 1030, 1030, 300]);
    assert_eq!(m.bounds[0].extremes, [[0, 0], [1, 0]]);
    assert_eq!(m.ratio, [1104, 2000]);
    assert!(duel::repeated(&a, &b[..30]).is_none());
    assert!(duel::repeated(&a, &a).is_none());
    let copied = Cost::evaluate(&[a, a], "s".into(), true)?;
    assert_eq!(copied.reason.as_deref(), Some("identical_series"));
    for k in 0..6 {
        let mut bad = b;
        bad[29][k] = 0;
        assert!(duel::repeated(&a, &bad).is_none());
    }
    let mut outlier = b;
    outlier[30][2] = 1031;
    let held = Cost::evaluate(&[a, outlier], "s".into(), true)?;
    assert_eq!(held.bounds[0].extremes[1], [1, 30]);
    assert_eq!(held.reason.as_deref(), Some("baseline_elapsed_ns_spread"));
    Ok(())
}

#[test]
fn two_locally_fast_controls_can_still_reverse_or_drift() -> Result<()> {
    let a = run(1000, 900);
    let b = run(1800, 1600);
    for r in [&a, &b] {
        assert_eq!(duel::assess_single(r).unwrap()["eligible"], true)
    }
    for (x, y) in [(a, b), (b, a)] {
        let t = duel::repeated(&x, &y).unwrap();
        assert_eq!(t["eligible"], false);
        assert!(
            t["reasons"]
                .as_array()
                .unwrap()
                .contains(&json!("elapsed_ns_regression"))
        );
        assert_eq!(t["ratio_milli"][0], 625);
    }
    let mut b = a;
    b[29][5] = 4300;
    let m = Cost::evaluate(&[a, b], "s".into(), true)?;
    assert_eq!(m.bounds[3].extremes[1], [1, 29]);
    assert!(m.reason.is_some());
    Ok(())
}

fn graph(run: usize, c: char) -> Graph {
    let key = "f".repeat(64);
    let s = c.to_string().repeat(64);
    let mut g = Graph {
        review: Some(crate::Review {
            source: key.clone(),
            digest: s.clone(),
        }),
        ..Default::default()
    };
    g.data.nodes.insert(format!("evidence/{s}"));
    g.repos.insert("wtn-zyme".into(), "a".repeat(40));
    g.ledger = Some(json!([[
        "source",
        [key, run, 1, plan::catalog().anchor],
        "arm64_linux",
        s
    ]]));
    g
}

#[test]
fn task_origin_and_attempts_cannot_substitute_for_distinct_runs() {
    let a = graph(2, 'a');
    let valid = |g: &Graph| bind([&a, g], &json!(["host_pins"])).is_ok();
    assert!(valid(&graph(3, 'b')));
    assert!(!valid(&graph(2, 'b')));
    assert!(!valid(&graph(3, 'a')));
    for (p, x) in [
        ("/0/1/0", json!("c".repeat(64))),
        ("/0/1/2", json!(0)),
        ("/0/1/3", json!("other")),
        ("/0/2", json!("arm64_apple")),
        ("/0/3", json!("a".repeat(64))),
    ] {
        let mut b = graph(3, 'b');
        *b.ledger.as_mut().unwrap().pointer_mut(p).unwrap() = x;
        assert!(!valid(&b));
    }
    let mut b = graph(3, 'b');
    b.repos.insert("wtn".into(), "b".repeat(40));
    assert!(!valid(&b));
    let mut b = graph(2, 'b');
    b.ledger.as_mut().unwrap()[0][1][2] = json!(99);
    assert!(!valid(&b));
}

#[test]
fn compiler_uses_the_real_smaller_baseline_when_either_run_holds() -> Result<()> {
    let spec = json!(["id", 821, [0, 0, 1], [80, 43, 113], ["p", "q", "r"], 2]);
    let primary = json!([
        "optimize",
        "id",
        821,
        1,
        null,
        [1, 2],
        [100, 43, 113],
        ["raw", "q", "r"],
        2
    ]);
    let secondary = json!([
        "optimize",
        "id",
        821,
        0,
        "inconclusive",
        [1, 2],
        [100, 80, 113],
        ["raw", "p", "r"],
        2
    ]);
    assert_eq!(score::program(&primary, &primary, &spec, None)?, primary);
    for (a, b) in [(&primary, &secondary), (&secondary, &primary)] {
        assert!(score::program(a, b, &spec, None).is_err());
        assert_eq!(
            score::program(a, b, &spec, Some("inconclusive"))?,
            secondary
        );
    }
    let pooled = score::program(&primary, &primary, &spec, Some("combined_spread"))?;
    assert_eq!(pooled[3], 0);
    assert_eq!(pooled[7], secondary[7]);
    for p in [
        "/1", "/2", "/3", "/4", "/5/0", "/5/1", "/6/0", "/6/1", "/6/2", "/7/0", "/7/1", "/7/2",
        "/8",
    ] {
        let mut bad = secondary.clone();
        *bad.pointer_mut(p).unwrap() = Value::Null;
        assert!(
            score::program(&primary, &bad, &spec, Some("hold")).is_err(),
            "{p}"
        )
    }
    Ok(())
}

#[test]
fn train_does_not_grant_holdout_or_other_resources() -> Result<()> {
    let a = std::array::from_fn(|i| [i as u64, (i % 2) as u64, 100000, 200000, 100, 200]);
    let mut b = a;
    b[0][2] += 1;
    let make = || Cost::evaluate(&[a, b], "s".into(), true);
    let mut c = Card {
        arm: [true; 2],
        ..Default::default()
    };
    assert!(c.reason().is_some());
    c.costs.push(("train", make()?));
    c.costs.push(("holdout", make()?));
    assert_eq!(c.thousand(), [true; 2]);
    c.arm[1] = false;
    assert_eq!(c.thousand(), [false; 2]);
    c.arm[1] = true;
    c.costs[1].1.reason = Some("spread".into());
    assert_eq!(c.thousand(), [false; 2]);
    c.costs
        .push(("train_128", Cost::evaluate(&[a, a], "peer".into(), false)?));
    c.costs[1].1.reason = None;
    assert_eq!(c.thousand(), [false; 2]);
    Ok(())
}

#[test]
fn bounded_calls_only() {
    let ok = |v: &[&str]| mode(&v.iter().map(|s| (*s).to_string()).collect::<Vec<_>>());
    assert!(ok(&[]) && ok(&["17"]) && ok(&["5"]));
    assert!(ok(&["84", "x", "1", "8388608", "1"]));
    for value in ["0", "+1", "01", "8388609", "1.0", "-1"] {
        assert!(!ok(&["84", "x", value, "5"]));
    }
    assert!(!ok(&["84", "x", "2", "5", "2"]) && !ok(&["17", "5"]));
}

#[test]
fn origin_and_pair_controls_fit_two_hundred_fifty_six_byte_pages() {
    let mut g = graph(9, 'a');
    let gate = "e".repeat(64);
    let stamp = json!([u64::MAX, u64::MAX, gate, gate]);
    let artifact = json!([u64::MAX, format!("sha256:{gate}"), "z5-z0-1"]);
    let mut index = super::Index {
        epoch: gate.clone(),
        proof: json!([
            "a".repeat(40),
            gate,
            "arm64_linux",
            stamp,
            stamp,
            ["github", artifact, artifact],
            gate
        ]),
        images: Default::default(),
        series: Default::default(),
    };
    index.series[1].insert(
        "id".to_string(),
        Card {
            arm: [true, false],
            blocked: Some("disagreement".into()),
            ..Default::default()
        },
    );
    g.replica = Some(Box::new(index));
    let mut q = json!(["work", ["replicate", "source"], 256, null]);
    let mut seen = 0;
    loop {
        let call = if seen == 0 {
            json!(["work", q[1], 256])
        } else {
            q.clone()
        };
        let v = g.ask(&call).unwrap();
        assert!(v[0].is_string() && v.to_string().len() < 256, "{v}");
        seen += v[3].as_array().unwrap().len();
        if v[2].is_null() {
            assert_eq!(seen, 9);
            break;
        }
        assert_eq!(v[2][1], seen);
        q[3] = v[2].clone();
    }
    let winner = g.work_rows(&json!(["optimize", "id"])).unwrap();
    assert_eq!(
        winner,
        g.work_rows(&json!(["replicate", "resident", "id"]))
            .unwrap()
    );
    assert_eq!(winner[1][1], false);
    assert!(g.work_rows(&json!(["optimize", "unknown"])).is_none());
    assert!(
        g.ask(&json!(["work", q[1], 256, ["0".repeat(32), 0]]))
            .is_none()
    );
}
