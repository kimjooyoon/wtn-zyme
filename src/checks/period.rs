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
    let mut costs = [[[0; N]; 2]; 3];
    for i in 0..N {
        let [wtn, _, legacy] = sample(&controls[i], i)?;
        let [encode, decode] = sample(&trials[i], i)?;
        let combined = [encode[0] + decode[0], encode[1].max(decode[1])];
        if combined[0] >= CEILING {
            return Err((31, i));
        }
        for (arm, pair) in costs.iter_mut().zip([wtn, legacy, combined]) {
            arm[0][i] = pair[0];
            arm[1][i] = pair[1];
        }
    }
    let rows = [
        grade("wtn.snapshot", 98, [costs[0], costs[2]]),
        grade("bridge.77", 98, [costs[1], costs[2]]),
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
