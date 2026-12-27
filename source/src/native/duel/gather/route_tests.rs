use super::super::Row;
use super::decide;
use serde_json::json;

fn pairs(ns: u64, peak: u64) -> Vec<Row> {
    (0..31)
        .map(|i| [i, i % 2, 10_000, 20_000, ns, peak])
        .collect()
}

fn expect(samples: &[Vec<Row>], mode: Option<u8>, decision: &str) {
    let route = decide(samples).unwrap();
    assert_eq!(route.get("selected"), Some(&json!(mode)), "{route}");
    assert_eq!(route["decision"], decision, "{route}");
    assert_eq!(route["dispatch"], false, "{route}");
}

#[test]
fn tied_times_use_the_maximum_peak_then_the_lower_mode() {
    let mut samples = [
        pairs(5000, 8000),
        pairs(5000, 8000),
        pairs(9000, 19000),
        pairs(1000, 3000),
    ];
    expect(&samples, Some(73), "validated");
    samples[1] = pairs(5000, 8100);
    samples[0][7][5] = 8240;
    expect(&samples, Some(75), "validated");
    samples[0][7][5] = 8100;
    expect(&samples, Some(73), "validated");
}

#[test]
fn the_second_slowest_time_sets_p95_ahead_of_median_and_peak() {
    let mut samples = [
        pairs(5000, 8000),
        pairs(5001, 9000),
        pairs(3000, 7000),
        pairs(6000, 9000),
    ];
    samples[0][8][4] = 5150;
    expect(&samples, Some(73), "validated");
    samples[0][12][4] = 5002;
    expect(&samples, Some(75), "validated");
    samples.swap(0, 1);
    expect(&samples, Some(73), "validated");
}

#[test]
fn only_eligible_training_arms_compete_on_absolute_cost() {
    let mut samples = [
        pairs(9700, 19400),
        pairs(1000, 20001),
        pairs(5000, 10000),
        pairs(2000, 4000),
    ];
    expect(&samples, None, "training");
    samples[0] = pairs(9700, 19399);
    expect(&samples, Some(73), "validated");
    samples[1] = pairs(9699, 20000);
    expect(&samples, Some(75), "validated");
    for row in &mut samples[0] {
        row[2] = 100_000;
        row[3] = 200_000;
    }
    expect(&samples, Some(75), "validated");
    samples[1][23][2] = 9999;
    expect(&samples, Some(75), "validated");
    samples[1][23][2] = 9998;
    expect(&samples, Some(73), "validated");
}

#[test]
fn rank_reversal_and_failed_holdout_never_select_the_runner_up() {
    for (winner, mode) in [(0, 73), (1, 75)] {
        let mut samples = [
            pairs(7000, 8000),
            pairs(7000, 8000),
            pairs(1000, 2000),
            pairs(1000, 2000),
        ];
        samples[winner] = pairs(5000, 9000);
        samples[winner + 2] = pairs(9699, 20000);
        expect(&samples, Some(mode), "validated");
        samples[winner + 2][30][4] = 9700;
        expect(&samples, None, "holdout");
        samples[winner + 2] = pairs(10001, 500);
        expect(&samples, None, "holdout");
        samples[winner + 2] = pairs(8000, 20001);
        expect(&samples, None, "holdout");
    }
}

#[test]
fn spread_limit_applies_to_both_sides_of_the_chosen_holdout() {
    let samples = [
        pairs(6000, 8000),
        pairs(5000, 9000),
        pairs(4000, 5000),
        pairs(5000, 10000),
    ];
    for column in 2..6 {
        let mut changed = samples.clone();
        changed[3][6][column] = samples[3][6][column] * 103 / 100;
        expect(&changed, Some(75), "validated");
        changed[3][6][column] += 1;
        expect(&changed, None, "holdout");
        changed.swap(2, 3);
        expect(&changed, Some(75), "validated");
    }
}

#[test]
fn every_series_must_have_exactly_thirty_one_pairs() {
    let samples = vec![pairs(5000, 8000); 4];
    expect(&samples, Some(73), "validated");
    for count in 0..4 {
        assert!(decide(&samples[..count]).is_err());
    }
    let mut extra = samples.clone();
    extra.push(pairs(5000, 8000));
    assert!(decide(&extra).is_err());
    for arm in 0..4 {
        let mut changed = samples.clone();
        changed[arm].push([31, 1, 10000, 20000, 5000, 8000]);
        assert!(decide(&changed).is_err(), "long arm {arm}");
        changed[arm].truncate(30);
        assert!(decide(&changed).is_err(), "short arm {arm}");
        changed[arm].clear();
        assert!(decide(&changed).is_err(), "absent arm {arm}");
    }
}

#[test]
fn invalid_evidence_is_an_error_even_when_that_arm_cannot_win() {
    let samples = [
        pairs(4000, 8000),
        pairs(5000, 8000),
        pairs(5000, 8000),
        pairs(5000, 8000),
    ];
    for arm in 0..4 {
        for (col, value) in [(0, 28), (1, 1), (2, 0), (3, 0), (4, 0), (5, 0)] {
            let mut changed = samples.clone();
            changed[arm][30][col] = value;
            assert!(decide(&changed).is_err(), "arm {arm} column {col}");
        }
    }
    let mut none = samples;
    none[0] = pairs(10000, 20000);
    none[1] = pairs(10000, 20000);
    expect(&none, None, "training");
    none[3].swap(12, 14);
    assert!(decide(&none).is_err());
}
