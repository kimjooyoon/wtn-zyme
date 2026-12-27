use super::{
    GATHER_ID, GATHER_PROOF, PAIRS, Path, Result, Row, SUBJECTS, Task, Value, WARM, check, choice,
    hash, json, launch, receipt,
};

mod live_pages;
#[cfg(test)]
mod route_tests;
mod shuffled;
pub(super) mod trace;

const MODES: [u8; 2] = [73, 75];
const ORDER: [[u8; 3]; 4] = [[1, 73, 75], [75, 73, 1], [1, 75, 73], [73, 75, 1]];
const GROUPS: [&str; 2] = ["canceled", "active"];
type Triple = [u64; 8];

pub(super) fn tasks(group: usize) -> Result<[Task; 2]> {
    if group == 1 {
        return live_pages::make();
    }
    let make = |(rounds, salt)| -> Result<Task> {
        let [batch, reads, answers] = shuffled::make(rounds, salt).ok_or("gather_fixture")?;
        Ok(Task {
            batch,
            reads,
            answers,
            ack: Vec::new(),
        })
    };
    Ok([make(SUBJECTS[0])?, make(SUBJECTS[1])?])
}

fn subject(task: &Task) -> Value {
    let mut v = receipt::identity(task, 1);
    v[0] = json!(task.reads.iter().filter(|&&b| b == b'\n').count());
    v
}

fn measure(task: &Task, wt: &Path, zy: &Path) -> Result<Vec<Triple>> {
    let mut measured = Vec::with_capacity(PAIRS);
    for n in 0..WARM + PAIRS {
        let slot = (n + ORDER.len() - WARM % ORDER.len()) % ORDER.len();
        let mut costs = [[0; 2]; 3];
        for mode in ORDER[slot] {
            let (arm, bin) = match mode {
                1 => (0, wt),
                73 => (1, zy),
                75 => (2, zy),
                _ => return Err("gather_mode".into()),
            };
            costs[arm] = task.run(bin, mode)?;
        }
        if n >= WARM {
            let [[a, b], [c, d], [e, f]] = costs;
            measured.push([(n - WARM) as u64, slot as u64, a, b, c, d, e, f]);
        }
    }
    Ok(measured)
}

fn reject(zy: &Path) -> Result<()> {
    let ledger = b"deposit a0 200\n";
    let dir = launch::fresh(ledger)?;
    let mut input = (0..16)
        .map(|i| format!("balance a{i} c{i}\n"))
        .collect::<String>();
    input.push_str("balance a1 c65536\n");
    let out = launch::run(zy, 75, &dir.0, input.as_bytes(), 0)?;
    launch::image(&dir.0, ledger)?;
    check(
        out.status.code() == Some(1) && out.stderr == b"[-1,27,16]\n",
        "gather_prefix",
    )
}

pub(super) fn collect(wt: &Path, zy: &Path) -> Result<Value> {
    reject(zy)?;
    let mut rows = Vec::new();
    for (group, name) in GROUPS.iter().enumerate() {
        for task in tasks(group)? {
            rows.push(trace::seal(name, &task, measure(&task, wt, zy)?)?);
        }
    }
    Ok(json!({"rows":rows,"rejection":[75,27,16,0],"order":ORDER,"trace":1}))
}

pub(super) fn split(series: &Value) -> Result<[Vec<Row>; 2]> {
    let mut samples = [Vec::with_capacity(PAIRS), Vec::with_capacity(PAIRS)];
    let rows = series.as_array().ok_or("gather_trace")?;
    check(rows.len() == PAIRS, "gather_pairs")?;
    for (n, row) in rows.iter().enumerate() {
        let [i, slot, ns, rss, a, b, c, d]: Triple = serde_json::from_value(row.clone())?;
        check(
            i == n as u64 && slot == (n % ORDER.len()) as u64,
            "gather_order",
        )?;
        let first = u64::from(ORDER[slot as usize][0] != 1);
        samples[0].push([i, first, ns, rss, a, b]);
        samples[1].push([i, first, ns, rss, c, d]);
    }
    Ok(samples)
}

fn decide(samples: &[Vec<Row>]) -> Result<Value> {
    check(samples.len() == 4, "gather_shape")?;
    let mut measures = Vec::new();
    for series in samples {
        check(series.len() == PAIRS, "gather_count")?;
        measures.push(choice::assess(series).ok_or("gather_cost")?);
    }
    let mut route = receipt::select("snapshot", MODES, &measures[..2], &measures[2..])?;
    route["measures"] = measures.into();
    Ok(route)
}

pub(super) fn replay(raw: &Value) -> Result<Value> {
    let rows = raw["rows"].as_array().ok_or("gather_input")?;
    let bound = raw.get("trace").is_some();
    check(
        (!bound || raw["trace"] == 1)
            && raw
                .as_object()
                .is_some_and(|s| s.len() == 3 + usize::from(bound))
            && rows.len() == GROUPS.len() * 2
            && raw["order"] == json!(ORDER)
            && raw["rejection"] == json!([75, 27, 16, 0]),
        "gather_binding",
    )?;
    let mut reports = Vec::new();
    for (group, name) in GROUPS.iter().enumerate() {
        let mut samples = Vec::with_capacity(4);
        for (index, t) in tasks(group)?.iter().enumerate() {
            let row = &rows[group * 2 + index];
            trace::verify(row, name, t, bound)?;
            samples.extend(split(&row[2])?);
        }
        let mut route = decide(&samples)?;
        route["group"] = json!(name);
        reports.push(route);
    }
    Ok(
        json!({"id":GATHER_ID,"proof":hash(GATHER_PROOF.1),"modes":MODES,"routes":reports,
        "subject_fields":["queries","stdin_B","stdin_sha256","stdout_B","stdout_sha256","ledger_sha256"],
        "fields":["index","order","wtn_ns","wtn_peak_B","73_ns","73_peak_B","75_ns","75_peak_B"],
        "authority":[],"promote":false,"dispatch":false}),
    )
}

pub(super) fn pages(v: &Value) -> Result<Vec<Value>> {
    let mut out = vec![
        json!([
            "gather",
            GATHER_ID,
            GATHER_PROOF.0,
            v["proof"],
            "triads",
            PAIRS,
            "authority",
            []
        ]),
        json!([
            "gather",
            "group",
            "split",
            "mode",
            "p50_ns",
            "peak_B",
            "stable_gain",
            "1000x",
            "hold"
        ]),
    ];
    for route in v["routes"].as_array().ok_or("gather_results")? {
        out.push(json!([
            "gather",
            route["group"],
            "selected",
            route["selected"],
            route["decision"],
            "dispatch",
            false
        ]));
        for (i, m) in route["measures"]
            .as_array()
            .ok_or("gather_points")?
            .iter()
            .enumerate()
        {
            let a = &m["baseline"];
            let b = &m["candidate"];
            out.push(json!([
                "gather",
                route["group"],
                (["train", "holdout"][i / 2]),
                MODES[i % 2],
                [a[0][1], b[0][1]],
                [a[1][4], b[1][4]],
                m["eligible"],
                [m["speed_1000x"], m["memory_1000x"]],
                m["reasons"]
            ]));
        }
    }
    Ok(out)
}
#[cfg(test)]
mod tests {
    use super::*;

    fn fixture() -> Result<Value> {
        let mut rows = Vec::new();
        for (g, group) in GROUPS.iter().enumerate() {
            for t in tasks(g)? {
                let costs: Vec<_> = (0..PAIRS as u64)
                    .map(|i| [i, i % 4, 10000 + i, 20000 + i, 7000, 15000, 5000, 13000])
                    .collect();
                rows.push(json!([group, subject(&t), costs]));
            }
        }
        Ok(json!({"rows":rows,"order":ORDER,"rejection":[75,27,16,0]}))
    }

    #[test]
    fn one_observation_per_reference_binds_both_arms_and_the_schedule() -> Result<()> {
        let data = fixture()?;
        let [x, y] = split(&data["rows"][0][2])?;
        for (a, b) in x.iter().zip(&y) {
            assert_eq!(a[..4], b[..4]);
            assert_eq!(a[2], 10000 + a[0]);
            assert_eq!(a[1], a[0] % 2);
        }
        for (path, replacement) in [
            ("/order/0/1", json!(75)),
            ("/rows/0/2/0/1", json!(2)),
            ("/rows/1/0", json!("active")),
            ("/rows/0/1/2", json!("0".repeat(64))),
            ("/rows/0/1/4", json!("0".repeat(64))),
            ("/rows/0/1/5", json!("0".repeat(64))),
            (
                "/rows/0/2/3",
                json!([3, 3, 100, 200, 70, 30, 90, 200, 50, 10]),
            ),
            ("/rejection/3", json!(1)),
        ] {
            let mut bad = data.clone();
            *bad.pointer_mut(path).unwrap() = replacement;
            assert!(replay(&bad).is_err(), "{path}");
        }
        let mut switched = data;
        switched["rows"].as_array_mut().unwrap().swap(2, 3);
        assert!(replay(&switched).is_err());
        Ok(())
    }

    #[test]
    fn evidence_is_discoverable_without_expanding_the_ledger_query() -> Result<()> {
        let v = replay(&fixture()?)?;
        assert_eq!(v["routes"][1]["selected"], 75);
        assert_eq!(v["dispatch"], false);
        assert_eq!(v["authority"], json!([]));
        assert!(crate::plan::catalog().items.contains_key(GATHER_ID));
        let mut rows = vec![
            json!(["source", "pin"]),
            json!(["pins", "rev"]),
            json!(["review", "example"]),
        ];
        let mut g = crate::Graph {
            ledger: Some(json!(rows)),
            ..Default::default()
        };
        assert_eq!(g.work_rows(&json!("gather")).unwrap()[0][0], "hold");
        rows.extend(pages(&v)?);
        g.ledger = Some(json!(rows));
        let gathered = g.work_rows(&json!("gather")).unwrap();
        assert_eq!(gathered.len(), 14);
        assert_eq!(gathered[2][1], GATHER_ID);
        assert_eq!(g.work_rows(&json!("ledger")).unwrap(), rows[..3]);
        assert!(serde_json::to_vec(&gathered)?.len() < 4096);
        Ok(())
    }
}
