use super::{OnceLock, R, Value, json, list, n, schema, view::paired::grade};

const N: usize = 31;
const CEILING: u64 = 1 << 39;

pub fn contract() -> &'static Value {
    static DATA: OnceLock<Value> = OnceLock::new();
    DATA.get_or_init(|| serde_json::from_str(include_str!("../../ci/period.json")).unwrap())
}

fn sample<const ARMS: usize>(v: &Value, i: usize) -> R<[[u64; 2]; ARMS]> {
    let [id, first, data] = list(v)? else {
        return Err((31, i));
    };
    if n(id)? != i as u64 || n(first)? != (i % ARMS) as u64 || list(data)?.len() != ARMS {
        return Err((31, i));
    }
    let mut out = [[0; 2]; ARMS];
    for (arm, pair) in out.iter_mut().zip(list(data)?) {
        let [ns, rss] = list(pair)? else {
            return Err((31, i));
        };
        *arm = [n(ns)?, n(rss)?];
        if arm.iter().any(|x| !(1..CEILING).contains(x)) {
            return Err((31, i));
        }
    }
    Ok(out)
}

pub fn score(cycle: &Value, packed: &Value) -> R<Value> {
    evaluate(cycle, packed, None)
}

pub fn score_for_profile(cycle: &Value, packed: &Value, profile: &Value) -> R<Value> {
    evaluate(cycle, packed, Some(profile))
}

fn evaluate(cycle: &Value, packed: &Value, profile: Option<&Value>) -> R<Value> {
    let ([subject, controls], [witness, trials]) = (list(cycle)?, list(packed)?) else {
        return Err((31, 0));
    };
    if subject != &schema()["cycle"]["profiles"][0]
        || witness != &contract()["witness"]
        || witness[2] != subject[3][3]
        || list(controls)?.len() != N
        || list(trials)?.len() != N
    {
        return Err((31, 0));
    }
    let mut costs = [[[0; N]; 2]; 4];
    for i in 0..N {
        let [wtn, prior, legacy] = sample(&controls[i], i)?;
        let [encode, decode] = sample(&trials[i], i)?;
        let combined = [encode[0] + decode[0], encode[1].max(decode[1])];
        if combined[0] >= CEILING {
            return Err((31, i));
        }
        for (arm, pair) in costs.iter_mut().zip([wtn, prior, legacy, combined]) {
            arm[0][i] = pair[0];
            arm[1][i] = pair[1];
        }
    }
    let [wtn, prior, legacy, combined] = costs;
    if let Some(profile) = profile {
        let rows = [
            grade("wtn.snapshot", 77, [wtn, legacy]),
            grade("bridge.75", 77, [prior, legacy]),
        ];
        if profile != &json!({"subject":subject,"rows":rows}) {
            return Err((31, 0));
        }
    }
    let rows = [
        grade("wtn.snapshot", 98, [wtn, combined]),
        grade("bridge.77", 98, [legacy, combined]),
    ];
    let choice = if rows.iter().all(|r| r["choice"] == 98) {
        98
    } else {
        0
    };
    let raw = n(&witness[2][0])?;
    let wire = n(&witness[1][0])?;
    if wire == 0 || wire >= raw {
        return Err((31, 0));
    }
    Ok(json!({
        "v":1,"pairs":N,"limit_bp":300,"order":"rotate3_alternate_first_last",
        "metrics":["serial_elapsed_ns","max_child_peak_rss_B"],"rows":rows,
        "choice":choice,"wire_choice":98,"bytes":[raw,wire],"wire_1000x":raw/wire>=1000,
        "dispatch":false,"retry":false,"promote":false
    }))
}

#[test]
fn every_control_median_must_match_the_rotated_samples() {
    let controls: Vec<_> = (0..N)
        .map(|i| {
            let d = usize::from(i == N - 1);
            json!([
                i,
                i % 3,
                [[200 + d, 300 + d], [120 + d, 140 + d], [100 + d, 110 + d]]
            ])
        })
        .collect();
    let profiles = json!([0, 1].map(|k| json!([schema()["cycle"]["profiles"][k], controls])));
    let reference = super::view::paired::triple("cycle", &profiles).unwrap();
    let profile = &reference["profiles"][0];
    let trials: Vec<_> = (0..N)
        .map(|i| json!([i, i % 2, [[40, 80], [40, 90]]]))
        .collect();
    let packed = json!([contract()["witness"], trials]);
    let check = |p: &Value| score_for_profile(&profiles[0], &packed, p);
    assert_eq!(
        check(profile).unwrap(),
        score(&profiles[0], &packed).unwrap()
    );
    for metric in 0..2 {
        for arm in 0..3 {
            let mut changed = profile.clone();
            let rows = &mut changed["rows"];
            let bounds = match arm {
                0 | 1 => &mut rows[arm]["before"][metric],
                _ => &mut rows[0]["after"][metric],
            };
            bounds[1] = bounds[2].clone();
            if arm == 2 {
                rows[1]["after"] = rows[0]["after"].clone();
            }
            assert!(check(&changed).is_err(), "{arm} {metric}");
        }
    }
}
