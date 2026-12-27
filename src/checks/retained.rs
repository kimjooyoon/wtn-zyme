use super::{OnceLock, R, Value, json, list, n, view::paired::grade};

const N: usize = 31;
const CEILING: u64 = 1 << 39;

pub fn contract() -> &'static Value {
    static DATA: OnceLock<Value> = OnceLock::new();
    DATA.get_or_init(|| serde_json::from_str(include_str!("../../ci/retained.json")).unwrap())
}

fn serial(stages: &Value, count: usize, i: usize) -> R<[u64; 2]> {
    let stages = list(stages)?;
    if stages.len() != count {
        return Err((31, i));
    }
    let mut total = [0; 2];
    for stage in stages {
        let [time, peak] = list(stage)? else {
            return Err((31, i));
        };
        let (time, peak) = (n(time)?, n(peak)?);
        if !(1..CEILING).contains(&time) || !(1..CEILING).contains(&peak) {
            return Err((31, i));
        }
        total[0] += time;
        total[1] = total[1].max(peak);
    }
    if total[0] >= CEILING {
        return Err((31, i));
    }
    Ok(total)
}

pub fn score(samples: &Value) -> R<Value> {
    let [witness, trials] = list(samples)? else {
        return Err((31, 0));
    };
    if witness != &contract()["witness"] || list(trials)?.len() != N {
        return Err((31, 0));
    }
    let mut costs = [[[0; N]; 2]; 3];
    for (i, item) in list(trials)?.iter().enumerate() {
        let [id, first, arms] = list(item)? else {
            return Err((31, i));
        };
        if n(id)? != i as u64 || n(first)? != (i % 3) as u64 || list(arms)?.len() != 3 {
            return Err((31, i));
        }
        for (j, arm) in costs.iter_mut().enumerate() {
            let pair = serial(&arms[j], if j == 1 { 1 } else { 2 }, i)?;
            arm[0][i] = pair[0];
            arm[1][i] = pair[1];
        }
    }
    let [wtn, plain, packed] = costs;
    let rows = [
        grade("wtn.add+snapshot", 78, [wtn, plain]),
        grade("wtn.add+snapshot", 101, [wtn, packed]),
        grade("program.78", 101, [plain, packed]),
    ];
    let choice = if rows[1]["choice"] == 101 && rows[2]["choice"] == 101 {
        101
    } else if rows[0]["choice"] == 78 {
        78
    } else {
        0
    };
    let digests = &witness[3];
    let bytes = |i: usize| n(&digests[i][0]);
    let request = [bytes(0)? + bytes(1)?, bytes(2)?];
    let response = [bytes(3)? + bytes(4)?, bytes(3)? + bytes(5)?];
    if request.contains(&0) || response.contains(&0) || response[0] <= response[1] {
        return Err((31, 0));
    }
    Ok(json!({
        "v":1,"pairs":N,"order":"rotate3","limit_bp":300,"work":witness[0],
        "arms":["wtn.add+snapshot","program.78","program.101+99"],
        "metrics":["serial_elapsed_ns","max_child_peak_rss_B"],"rows":rows,
        "scope":"fresh_unsigned_separate_rss","compile_included":false,
        "stdin_B":request,"response_B":response,
        "wire_choice":101,"response_1000x":response[0]/response[1]>=1000,
        "choice":choice,"promote":false,"dispatch":false,"retry":false
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn series(ns: u64, peak: u64) -> Value {
        let rows: Vec<_> = (0..N)
            .map(|i| {
                json!([
                    i,
                    i % 3,
                    [
                        [[9000, 8000], [1000, 10000]],
                        [[5000, 5000]],
                        [[1, 1], [ns, peak]]
                    ]
                ])
            })
            .collect();
        json!([contract()["witness"], rows])
    }

    #[test]
    fn same_observations_bound_every_comparison() {
        let mut input = series(4, 5);
        let fast = score(&input).unwrap();
        assert_eq!(fast["choice"], 101);
        assert_eq!(fast["rows"][2]["met_1000x"], json!([true, true]));
        assert_eq!(fast["rows"][1]["after"], fast["rows"][2]["after"]);
        assert_eq!(fast["rows"][0]["after"], fast["rows"][2]["before"]);
        assert_eq!(fast["rows"][0]["before"], fast["rows"][1]["before"]);
        assert_eq!(fast["dispatch"], false);
        for (ns, peak) in [(4999, 5000), (4850, 4900), (1, 5001), (5000, 1)] {
            let held = score(&series(ns, peak)).unwrap();
            assert_eq!(held["choice"], 78);
            assert_eq!(held["wire_choice"], 101);
        }
        input[1][30][2][0][1][0] = json!(1301);
        assert_eq!(score(&input).unwrap()["choice"], 0);
        input[1][30][2][0][1][0] = json!(1300);
        assert_eq!(score(&input).unwrap()["choice"], 101);
    }
}
