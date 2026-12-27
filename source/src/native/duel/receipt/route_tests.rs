use serde_json::{Value, json};

fn point(ns: u64, peak: u64) -> Value {
    json!({
        "eligible":true,
        "candidate":[[ns,ns,ns,ns,ns,0],[peak,peak,peak,peak,peak,0]]
    })
}

fn routes(measures: [Value; 8]) -> [Value; 2] {
    [
        super::route(&measures, 0).unwrap(),
        super::route(&measures, 1).unwrap(),
    ]
}

fn add(selected: Option<u8>, decision: &str) -> Value {
    json!({"task":"add","modes":[70,72],"selected":selected,
        "fallback":"wtn","decision":decision,"dispatch":false})
}

fn read(selected: Option<u8>, decision: &str) -> Value {
    json!({"task":"snapshot","modes":[71,73],"selected":selected,
        "fallback":"wtn","decision":decision,"dispatch":false})
}

#[test]
fn training_ties_use_lower_mode_even_when_holdout_favors_the_other() {
    let mut m = std::array::from_fn(|_| point(500, 900));
    m[5] = point(1, 1);
    m[7] = point(1, 1);
    let want = [add(Some(70), "validated"), read(Some(71), "validated")];
    assert_eq!(routes(m.clone()), want);
    assert_eq!(routes(m), want);
}

#[test]
fn p95_precedes_peak_and_tied_p95_uses_peak_maximum() {
    let mut m = std::array::from_fn(|_| point(1000, 2000));
    m[0]["candidate"][0] = json!([1000, 1000, 1020, 1025, 1030, 300]);
    m[1] = point(1001, 3000);
    m[1]["candidate"][0] = json!([1001, 1001, 1019, 1026, 1031, 300]);
    m[2]["candidate"][1] = json!([2000, 2000, 2000, 2000, 2060, 300]);
    m[3]["candidate"][1] = json!([2010, 2010, 2010, 2010, 2050, 200]);
    assert_eq!(
        routes(m),
        [add(Some(72), "validated"), read(Some(73), "validated")]
    );
}

#[test]
fn a_failed_holdout_never_promotes_the_training_runner_up() {
    let mut m = std::array::from_fn(|_| point(500, 900));
    m[1] = point(400, 800);
    m[2] = point(300, 700);
    m[5]["eligible"] = json!(false);
    assert_eq!(
        routes(m.clone()),
        [add(None, "holdout"), read(Some(71), "validated")]
    );
    m[5]["eligible"] = json!(true);
    m[6]["eligible"] = json!(false);
    assert_eq!(
        routes(m),
        [add(Some(72), "validated"), read(None, "holdout")]
    );
}

#[test]
fn all_training_and_holdout_masks_keep_the_training_pick_fixed() {
    for (costs, both_add, both_read) in [
        ([100, 200, 200, 100], 0usize, 3usize),
        ([200, 100, 100, 200], 1, 2),
        ([100, 100, 100, 100], 0, 2),
    ] {
        for training in 0usize..16 {
            let add_pick = [None, Some(0), Some(1), Some(both_add)][training & 3];
            let read_pick = [None, Some(2), Some(3), Some(both_read)][training >> 2];
            for holdout in 0usize..16 {
                let measures = std::array::from_fn(|i| {
                    let (cost, mask) = if i < 4 {
                        (costs[i], training)
                    } else {
                        (300 - costs[i - 4], holdout)
                    };
                    let mut v = point(cost, cost);
                    v["eligible"] = json!(mask & (1usize << (i % 4)) != 0);
                    v
                });
                let expected = [add_pick, read_pick].map(|pick| match pick {
                    None => (None, "training"),
                    Some(i) if holdout & (1usize << i) == 0 => (None, "holdout"),
                    Some(i) => (Some([70, 72, 71, 73][i]), "validated"),
                });
                let [(a, a_state), (b, b_state)] = expected;
                assert_eq!(
                    routes(measures),
                    [add(a, a_state), read(b, b_state)],
                    "costs={costs:?} training={training:04b} holdout={holdout:04b}"
                );
            }
        }
    }
}
