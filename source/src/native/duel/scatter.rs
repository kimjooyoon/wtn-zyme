use super::{
    PAIRS, Path, Result, Row, Task, Value, WARM, check, choice, gather, hash, json, launch,
    receipt, scale,
};
use std::{fmt::Write, process::Command, time::Instant};
use wtn_zyme::book::scatter::{Map, seal};

pub(crate) mod short;

#[cfg(test)]
mod tests;

pub(crate) const FILE: &str = "wtn-zyme/source/src/native/duel/scatter.rs";
pub(crate) const PROOF: (&str, &[u8]) = (
    "proof/ledger/scatter.smt2",
    include_bytes!("../../../../proof/ledger/scatter.smt2"),
);
pub(super) const ORDER: [[usize; 3]; 4] = [[0, 1, 2], [2, 1, 0], [0, 2, 1], [1, 2, 0]];

struct Prepared {
    frame: Vec<u8>,
    tag: String,
    id: Value,
    ns: u64,
}

pub(super) fn query(q: &str) -> Result<Value> {
    let word =
        |s: &str, p| -> Result<u16> { Ok(s.strip_prefix(p).ok_or("scatter_prefix")?.parse()?) };
    let args = q.strip_prefix("balance ").ok_or("scatter_verb")?;
    Ok(match args.split_once(' ') {
        None => json!([word(args, 'a')?]),
        Some((a, c)) => json!([word(a, 'a')?, word(c, 'c')?]),
    })
}

impl Prepared {
    fn new(t: &Task) -> Result<Self> {
        let rows = std::str::from_utf8(&t.reads)?
            .lines()
            .map(query)
            .collect::<Result<Vec<_>>>()?;
        let pin = hash(&t.batch);
        let q = json!([64, 103, pin, rows, 262144]);
        let mut agent = wtn_zyme::Agent::open(None).map_err(|_| "scatter_agent")?;
        let start = Instant::now();
        let out = agent.request(&q).map_err(|_| "scatter_compile")?;
        let ns = start.elapsed().as_nanos().try_into()?;
        let frame = hex::decode(out[6].as_str().ok_or("scatter_hex")?)?;
        let digest = seal(&frame);
        let tag = hex::encode(digest);
        let map = Map::open(&frame, &digest).map_err(|_| "scatter_open")?;
        check(
            out.as_array().is_some_and(|v| v.len() == 8)
                && out[0] == 64
                && out[1] == 103
                && out[2] == rows.len()
                && out[3] == map.keys().len()
                && out[4] == frame.len()
                && out[5] == tag
                && out[7] == false
                && hex::encode(map.revision()) == pin,
            "scatter_binding",
        )?;
        let mut text = String::with_capacity(t.reads.len());
        for (actor, cursor) in map.queries() {
            write!(text, "balance a{actor}")?;
            if let Some(c) = cursor {
                write!(text, " c{c}")?;
            }
            text.push('\n');
        }
        check(text.as_bytes() == t.reads, "scatter_roundtrip")?;
        let id = json!([rows.len(), map.keys().len(), frame.len(), hash(&frame), tag]);
        Ok(Self { frame, tag, id, ns })
    }

    fn run(&self, t: &Task, bin: &Path) -> Result<[u64; 2]> {
        let root = launch::fresh(&t.batch)?;
        let mut cmd = Command::new(super::path("ZYME_METER")?);
        cmd.arg(bin).arg("103").arg(&root.0).arg(&self.tag);
        let out = launch::isolated(cmd, &root.0, &self.frame, t.answers.len())?;
        launch::image(&root.0, &t.batch)?;
        check(out.stdout == t.answers, "scatter_output")?;
        Ok(out.costs)
    }

    fn denied(
        &self,
        bin: &Path,
        task: &Task,
        actors: &[&str],
        corrupt: bool,
        code: u8,
    ) -> Result<()> {
        let dir = launch::fresh(&task.batch)?;
        let mut cmd = Command::new(bin);
        cmd.arg("103").arg(&dir.0).arg(&self.tag).args(actors);
        let mut input = self.frame.clone();
        if corrupt {
            *input.last_mut().ok_or("scatter_empty")? ^= 1;
        }
        let out = launch::capture(cmd, &dir.0, &input, 128)?;
        launch::image(&dir.0, &task.batch)?;
        let error = std::str::from_utf8(&out.stderr)?;
        check(
            out.status.code() == Some(1)
                && out.stdout.is_empty()
                && error.starts_with(&format!("[-1,{code},"))
                && error.ends_with("]\n"),
            "scatter_refusal",
        )
    }
}

pub(super) fn controls(bins: Option<(&Path, &Path)>) -> Result<Value> {
    let tasks = gather::tasks(1)?;
    let mut ids = Vec::new();
    for (i, t) in tasks.iter().enumerate() {
        let plan = Prepared::new(t)?;
        if let Some((wt, zy)) = bins {
            t.run(wt, 1)?;
            plan.run(t, zy)?;
            plan.denied(zy, &tasks[1 - i], &[], false, 19)?;
            plan.denied(zy, t, &["0", "65534"], false, 18)?;
            plan.denied(zy, t, &[], true, 31)?;
        }
        ids.push((receipt::identity(t, 1), plan.id));
    }
    Ok(json!([hash(PROOF.1), ids, [19, 18, 31]]))
}

pub(super) fn triad(t: &Task, wt: &Path, zy: &Path, mode: u8) -> Result<(Vec<Row>, Value)> {
    let plan = Prepared::new(t)?;
    let mut base = Vec::with_capacity(PAIRS);
    let mut extra = Vec::with_capacity(PAIRS);
    for n in 0..WARM + PAIRS {
        let order = (n + ORDER.len() - WARM % ORDER.len()) % ORDER.len();
        let mut costs = [[0; 2]; 3];
        for arm in ORDER[order] {
            costs[arm] = match arm {
                0 => t.run(wt, 1)?,
                1 => t.run(zy, mode)?,
                _ => plan.run(t, zy)?,
            };
        }
        if n >= WARM {
            let [[a, b], [c, d], [ns, rss]] = costs;
            let i = (n - WARM) as u64;
            base.push([i, i % 2, a, b, c, d]);
            extra.push([i, order as u64, ns, rss]);
        }
    }
    Ok((base, json!([plan.id, plan.ns, extra])))
}

fn measure(shared: &Value, aux: &Value) -> Result<(Value, Value)> {
    let base: Vec<Row> = serde_json::from_value(shared.clone())?;
    let extra: Vec<[u64; 4]> = serde_json::from_value(aux[2].clone())?;
    check(base.len() == PAIRS && extra.len() == PAIRS, "scatter_count")?;
    let mut rows = Vec::new();
    for (i, ([n, order, a, b, _, _], [j, slot, ns, rss])) in
        base.iter().copied().zip(extra).enumerate()
    {
        check(
            n == i as u64 && n == j && order == n % 2 && slot == n % 4,
            "scatter_order",
        )?;
        rows.push([n, order, a, b, ns, rss]);
    }
    let old = choice::assess(&base).ok_or("scatter_text")?;
    let new = choice::assess(&rows).ok_or("scatter_pair")?;
    Ok((old, new))
}

fn beats(prior: &Value, current: &Value) -> Result<bool> {
    let mut better = false;
    for k in 0..2 {
        let lo = u128::from(prior["candidate"][k][0].as_u64().ok_or("scatter_lower")?);
        let hi = u128::from(current["candidate"][k][4].as_u64().ok_or("scatter_upper")?);
        if hi > lo {
            return Ok(false);
        }
        better |= hi * 100 < lo * 97;
    }
    Ok(better)
}

pub(super) fn replay(raw: &Value, parent: &Value) -> Result<Vec<Value>> {
    let data = &raw["scatter"];
    check(
        data.as_array().is_some_and(|v| matches!(v.len(), 2 | 3)) && data[0] == controls(None)?,
        "scatter_control",
    )?;
    let shared = &raw["scale"][2][1];
    let count = if shared.is_null() {
        0
    } else {
        scale::SUBJECTS.len()
    };
    let series = data[1]
        .as_array()
        .filter(|s| s.len() == count)
        .ok_or("scatter_shape")?;
    let parent_ok = parent.as_array().ok_or("scatter_parent")?.iter().any(|r| {
        r[0] == "scale"
            && r[1] == "route"
            && r[2] == "snapshot"
            && r[3]["selected"].is_u64()
            && r[3]["selected"] == shared[0][0][0]
    });
    let mut pages = vec![
        json!([
            "scatter",
            "prepared",
            103,
            "WTN",
            1,
            "order",
            ORDER,
            "warm",
            WARM,
            "pairs",
            PAIRS,
            "limit_bp",
            choice::LIMIT_BP,
            "controls",
            2,
            data[0][2],
            "proof",
            PROOF.0,
            data[0][0]
        ]),
        json!([
            "scatter",
            "fields",
            "rows",
            "keys",
            "stdin_B",
            "frame_B",
            "stdout_B",
            "agent_compile_ns_once",
            "text_mode",
            "p50_ns_p95_ns_max_B",
            ["wtn", "text", "prepared"],
            "floor_milli",
            "spread_bp",
            "1000x",
            "hold"
        ]),
    ];
    let mut stable = count == 2;
    let mut ahead = count == 2;
    let probes = short::probes(raw)?;
    let large = series.iter().enumerate().map(|(j, extra)| short::Probe {
        subject: scale::SUBJECTS[j],
        mode: shared[j][0][0].clone(),
        sample: &shared[j][1],
        extra,
        base_path: format!("/ledger/raw/scale/2/1/{j}/1"),
        path: format!("/ledger/raw/scatter/1/{j}/2"),
    });
    if !probes.is_empty() {
        pages.push(json!([
            "scatter",
            "bounds",
            "rows",
            "eligible_wtn",
            "eligible_text",
            "beats_text",
            "text_min_ns_B",
            "prepared_max_ns_B"
        ]));
    }
    for probe in probes.into_iter().chain(large) {
        let v = probe.extra;
        let task = Task::new(probe.subject)?;
        let prepared = Prepared::new(&task)?;
        check(
            v.as_array().is_some_and(|v| v.len() == 3)
                && v[0] == prepared.id
                && v[1].as_u64().is_some_and(|ns| ns > 0),
            "scatter_identity",
        )?;
        let (prior, m) = measure(probe.sample, v)?;
        let profile = |summary: &Value, arm: &str| {
            json!([summary[arm][0][1], summary[arm][0][2], summary[arm][1][4]])
        };
        let bp = ["baseline", "candidate"].map(|a| [&m[a][0][5], &m[a][1][5]]);
        stable &= m["eligible"] == true;
        let wins = beats(&prior, &m)?;
        ahead &= prior["eligible"] == true && wins;
        pages.push(json!([
            "scatter",
            "pair",
            v[0][0],
            v[0][1],
            task.reads.len(),
            v[0][2],
            task.answers.len(),
            v[1],
            probe.mode,
            [
                profile(&m, "baseline"),
                profile(&prior, "candidate"),
                profile(&m, "candidate")
            ],
            m["ratio_milli"],
            bp,
            [m["speed_1000x"], m["memory_1000x"]],
            m["reasons"]
        ]));
        pages.push(json!([
            "scatter",
            "raw",
            probe.base_path,
            probe.path,
            v[0][3],
            v[0][4]
        ]));
        if data.get(2).is_some() {
            pages.push(json!([
                "scatter",
                "bounds",
                v[0][0],
                m["eligible"],
                prior["eligible"],
                wins,
                [prior["candidate"][0][0], prior["candidate"][1][0]],
                [m["candidate"][0][4], m["candidate"][1][4]]
            ]));
        }
    }
    let hold = if count == 0 {
        "screen"
    } else if !stable {
        "wtn_bounds"
    } else if !ahead {
        "text_bounds"
    } else if !parent_ok {
        "base_hold"
    } else {
        "validated_prepared"
    };
    pages.push(json!(["scatter","route",{"selected":(stable&&ahead&&parent_ok).then_some(103),
        "decision":hold,"charge":"prepared_frame_only","fallback":"wtn","authority":[],"promote":false,"dispatch":false}]));
    Ok(pages)
}
