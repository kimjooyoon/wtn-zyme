use super::*;

fn samples() -> Vec<Sample> {
    (0..PAIRS)
        .map(|i| {
            (
                i,
                i % 4,
                [[6000, 1024], [4000, 3000], [7000, 2000], [5000, 1500]],
            )
        })
        .collect()
}

#[test]
fn separate_costs_do_not_sum_memory_or_drop_a_slow_call() -> Result<()> {
    let mut rows = samples();
    let s = summarize(&rows)?;
    assert_eq!(s[0]["baseline"][0][1], 10000);
    assert_eq!(s[1]["baseline"][1][4], 3000);
    assert_eq!(s[0]["eligible"], true);
    let mut trials = vec![s; 4];
    assert_eq!(route(&trials)?["selected"], 104);
    rows[0].2[3][0] += 151;
    trials[3] = summarize(&rows)?;
    assert_eq!(trials[3][1]["candidate"][0][5], 302);
    let pick = route(&trials)?;
    assert_eq!(pick["decision"], "holdout");
    assert!(pick["selected"].is_null());
    assert_eq!(pick["dispatch"], false);
    assert_eq!(pick["retry"], false);
    trials.swap(3, 0);
    assert_eq!(route(&trials)?["selected"], 76);
    Ok(())
}

#[test]
fn order_gaps_zeros_and_overflow_cannot_select_a_program() {
    let mut rows = samples();
    assert!(summarize(&rows[..PAIRS - 1]).is_err());
    rows[8].1 = 1;
    assert!(summarize(&rows).is_err());
    rows[8].1 = 0;
    rows[9].2[0][1] = 0;
    assert!(summarize(&rows).is_err());
    rows[9].2[0] = [u64::MAX, 1];
    assert!(summarize(&rows).is_err());
}

#[test]
fn exact_replay_pins_both_arms_and_the_advanced_head() -> Result<()> {
    let mut all = vec![];
    for (seed, task) in run::cases()? {
        let c = run::Case::new(seed, task)?;
        all.push(json!([c.identity, [19, 22, 12], samples()]));
    }
    let mut raw = json!([hash(PROOF.1), controls::atomic(None)?, all]);
    let report = replay(&raw)?;
    assert_eq!(report[0][2]["selected"], 104);
    assert_eq!(report[6][2], "advance");
    assert_eq!(report[6][3], 7);
    assert_eq!(report[6][4], 186);
    assert_eq!(report[7][3], 24576);
    assert!(serde_json::to_vec(&report)?.len() < 3072);
    raw[2][0][0][10][1] = json!("0".repeat(64));
    assert!(replay(&raw).is_err());
    raw[2][0][0][10][1] = all[0][0][10][1].clone();
    raw[2].as_array_mut().unwrap().swap(1, 2);
    assert!(replay(&raw).is_err());
    Ok(())
}
