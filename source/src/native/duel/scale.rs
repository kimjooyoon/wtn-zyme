use super::{PAIRS, Path, Result, Row, Task, VARIANTS, Value, check, choice, hash, json, receipt};

pub(super) mod build;
#[cfg(test)]
mod tests;

pub(crate) const FILE: &str = "wtn-zyme/source/src/native/duel/scale.rs";
pub(crate) const PROOF: (&str, &[u8]) = (
    "proof/ledger/scale.smt2",
    include_bytes!("../../../../proof/ledger/scale.smt2"),
);

pub(super) const SUBJECTS: [(usize, u16); 2] = [(3072, 421), (4096, 1147)];
const KINDS: [&str; 2] = ["add", "snapshot"];
const PHASES: [&str; 5] = ["controls", "screen", "scale", "recovery", "gather"];

fn promising(v: &Value) -> bool {
    v["pairs"] == PAIRS
        && v["reasons"].as_array().is_some_and(|why| {
            why.iter().all(|r| {
                matches!(
                    r.as_str(),
                    Some(
                        "baseline_elapsed_ns_spread"
                            | "baseline_peak_bytes_spread"
                            | "candidate_elapsed_ns_spread"
                            | "candidate_peak_bytes_spread"
                    )
                )
            })
        })
}

struct Screen {
    candidate: Option<usize>,
    spend: bool,
}

fn screen(measures: &[Value], kind: usize) -> Result<Screen> {
    check(
        measures.len() == 2 * VARIANTS.len() && kind < 2,
        "scale_screen",
    )?;
    let mut choices = Vec::new();
    for i in [2 * kind, 2 * kind + 1] {
        let row = &measures[i];
        if promising(row) {
            let ns = row["candidate"][0][2].as_u64().ok_or("scale_p95")?;
            let peak = row["candidate"][1][4].as_u64().ok_or("scale_peak")?;
            choices.push((row["eligible"] != true, ns, peak, i));
        }
    }
    let candidate = choices.into_iter().min().map(|v| v.3);
    let spend = candidate.is_some_and(|i| promising(&measures[VARIANTS.len() + i]));
    Ok(Screen { candidate, spend })
}

pub(super) fn collect(
    wt: &Path,
    zy: &Path,
    input: &[Vec<Row>],
    short: Value,
) -> Result<(Value, Value)> {
    let measures = input
        .iter()
        .map(|v| choice::assess(v).ok_or("scale_pairs"))
        .collect::<std::result::Result<Vec<_>, _>>()?;
    let mut output = [Value::Null, Value::Null];
    let controls = super::scatter::controls(Some((wt, zy)))?;
    let mut extras = Vec::new();
    for (kind, slot) in output.iter_mut().enumerate() {
        let plan = screen(&measures, kind)?;
        if let Some(i) = plan.candidate.filter(|_| plan.spend) {
            let mode = VARIANTS[i];
            let mut series = Vec::new();
            for subject in SUBJECTS {
                let task = Task::new(subject)?;
                let pairs = if kind == 1 {
                    let (pairs, extra) = super::scatter::triad(&task, wt, zy, mode)?;
                    extras.push(extra);
                    pairs
                } else {
                    task.pair(wt, zy, mode)?
                };
                series.push((receipt::identity(&task, mode), pairs));
            }
            *slot = json!(series);
        }
    }
    Ok((json!(output), json!([controls, extras, short])))
}

fn list(v: &Value, n: usize) -> Result<&[Value]> {
    let items = v.as_array().ok_or("scale_rows")?;
    check(items.len() == n, "scale_count")?;
    Ok(items)
}

fn report(measures: &[Value], input: &Value, kind: usize) -> Result<Vec<Value>> {
    let plan = screen(measures, kind)?;
    let name = KINDS[kind];
    let mut out = Vec::new();
    let mut selected = None;
    let mut stages = Vec::new();
    let mut goals = [false; 2];
    let mut reason = "screen";
    if let Some(i) = plan.candidate {
        let mode = VARIANTS[i];
        let base = [&measures[i], &measures[i + VARIANTS.len()]];
        stages.extend(base.map(|v| v["eligible"] == true));
        reason = "screen_holdout";
        if plan.spend {
            goals = ["speed_1000x", "memory_1000x"].map(|k| base.iter().all(|v| v[k] == true));
            for (j, pair) in list(input, 2)?.iter().enumerate() {
                let item = list(pair, 2)?;
                let task = Task::new(SUBJECTS[j])?;
                check(item[0] == receipt::identity(&task, mode), "scale_identity")?;
                list(&item[1], PAIRS)?;
                let rows: Vec<Row> = serde_json::from_value(item[1].clone())?;
                let m = choice::assess(&rows).ok_or("scale_metrics")?;
                stages.push(m["eligible"] == true);
                goals[0] &= m["speed_1000x"] == true;
                goals[1] &= m["memory_1000x"] == true;
                let profile = |arm: &str| json!([m[arm][0][1], m[arm][0][2], m[arm][1][4]]);
                let bp = ["baseline", "candidate"].map(|arm| [&m[arm][0][5], &m[arm][1][5]]);
                out.push(json!([
                    "scale",
                    "pair",
                    name,
                    mode,
                    SUBJECTS[j].0 * 6,
                    profile("baseline"),
                    profile("candidate"),
                    m["ratio_milli"],
                    bp,
                    m["reasons"],
                    format!("/ledger/raw/scale/2/{kind}/{j}/1")
                ]));
            }
            reason = if stages.iter().all(|b| *b) {
                selected = Some(mode);
                "validated"
            } else if !stages[0] || !stages[1] {
                "base_unstable"
            } else if !stages[2] {
                "scale_training"
            } else {
                "scale_holdout"
            };
        }
    }
    check(plan.spend != input.is_null(), "scale_budget")?;
    out.insert(
        0,
        json!(["scale","route",name,{"probe":plan.candidate.map(|i|VARIANTS[i]),
        "spent_pairs":if plan.spend {2*PAIRS} else {0},"stable_gain":stages,"selected":selected,
        "decision":reason,"fallback":"wtn","1000x":goals,"dispatch":false}]),
    );
    Ok(out)
}

pub(super) fn replay(v: &Value, measures: &[Value], run: u64) -> Result<Vec<Value>> {
    let raw = list(v, 3)?;
    let builds = build::verify(&raw[0], run)?;
    let clocks: [u64; 5] = serde_json::from_value(raw[1].clone())?;
    check(!clocks.contains(&0), "scale_clock")?;
    let mut out = vec![
        json!([
            "scale",
            "policy",
            "pairs",
            PAIRS,
            "bp",
            choice::LIMIT_BP,
            "rank",
            ["stable", "p95_ns", "peak_B", "mode"],
            "max_extra_pairs",
            4 * PAIRS,
            "fallback",
            "wtn",
            "dispatch",
            false,
            "promote",
            false
        ]),
        json!([
            "scale",
            "fields",
            "task",
            "mode",
            "operations",
            ["p50_ns", "p95_ns", "peak_B"],
            ["p50_ns", "p95_ns", "peak_B"],
            "floor_milli",
            "spread_bp",
            "hold",
            "raw"
        ]),
    ];
    for (kind, input) in list(&raw[2], 2)?.iter().enumerate() {
        out.extend(report(measures, input, kind)?);
    }
    out.extend(builds);
    out.push(json!(["scale", "elapsed_ns", PHASES, clocks]));
    out.push(json!(["scale", "proof", PROOF.0, hash(PROOF.1)]));
    Ok(out)
}
