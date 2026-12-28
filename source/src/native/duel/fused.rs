use super::{PAIRS, Path, Result, Row, Value, check, choice, hash, json, receipt, scatter};
mod controls;
mod run;
#[cfg(test)]
mod tests;

pub(crate) const FILE: &str = "wtn-zyme/source/src/native/duel/fused.rs";
pub(crate) const PROOF: (&str, &[u8]) = (
    "proof/ledger/fused.smt2",
    include_bytes!("../../../../proof/ledger/fused.smt2"),
);
const NAMES: [&str; 4] = ["train", "holdout", "advance", "large"];
const MODES: [u8; 2] = [76, 104];
type Sample = (usize, usize, [[u64; 2]; 4]);

pub(in super::super) fn compare(args: &[String]) -> Result<Value> {
    use super::{WARM, path};
    let filter = match args {
        [] => None,
        [key] if NAMES.contains(&key.as_str()) => Some(key.as_str()),
        _ => return Err("fused_stage".into()),
    };
    let bins = [
        path("WTN")?,
        path("ZYME_PREVIOUS")?,
        path("ZYME_BRIDGE")?,
        path("ZYME_METER")?,
    ];
    let digests = || {
        bins.iter()
            .map(|p| Ok(hash(&std::fs::read(p)?)))
            .collect::<Result<Vec<_>>>()
    };
    let before = digests()?;
    check(before[1] != before[2], "fused_identical")?;
    let mut stages = Vec::new();
    for (label, (seed, task)) in NAMES.into_iter().zip(run::cases()?) {
        if filter.is_some_and(|v| v != label) {
            continue;
        }
        let case = run::Case::new(seed, task)?;
        case.original(&bins[0])?;
        let mut pairs = Vec::with_capacity(PAIRS);
        for k in 0..WARM + PAIRS {
            let order = (k + WARM) % 2;
            let mut paid = [[0; 2]; 2];
            for arm in [order, 1 - order] {
                paid[arm] = case.bridge(&bins[arm + 1], 1)?;
            }
            if k >= WARM {
                let [[a, b], [c, d]] = paid;
                pairs.push([(k - WARM) as u64, order as u64, a, b, c, d]);
            }
        }
        let measure = choice::assess(&pairs).ok_or("fused_measure")?;
        stages.push(json!([label, case.identity, measure, pairs]));
    }
    check(before == digests()?, "fused_changed")?;
    Ok(
        json!({"v":1,"mode":104,"platform":[std::env::consts::ARCH,std::env::consts::OS],
        "binary_order":["WTN","ZYME_PREVIOUS","ZYME_BRIDGE","ZYME_METER"],"bins":before,
        "scope":"prepared_frame_WTN_oracle_once","warmup":WARM,"stages":stages,
        "promote":false,"dispatch":false,"authority":[]}),
    )
}

pub(super) fn collect(wt: &Path, zy: &Path) -> Result<Value> {
    let mut subjects = Vec::new();
    let atomic = controls::atomic(Some((wt, zy)))?;
    for (seed, task) in run::cases()? {
        let case = run::Case::new(seed, task)?;
        controls::gates(&case, zy)?;
        let series = case.measure(wt, zy)?;
        subjects.push((case.identity, case.prep, series));
    }
    Ok(json!([hash(PROOF.1), atomic, subjects]))
}

pub(super) fn summarize(samples: &[Sample]) -> Result<[Value; 2]> {
    check(samples.len() == PAIRS, "fused_pairs")?;
    let mut arms: [Vec<Row>; 2] = std::array::from_fn(|_| Vec::with_capacity(PAIRS));
    for (i, (n, slot, paid)) in samples.iter().enumerate() {
        check(
            *n == i && *slot == i % scatter::ORDER.len() && !paid.iter().flatten().any(|&v| v == 0),
            "fused_order",
        )?;
        let first = scatter::ORDER[*slot][0] != 0;
        check(first == (i % 2 == 1), "fused_order")?;
        let [add, read, text, words] = *paid;
        let elapsed = add[0].checked_add(read[0]).ok_or("fused_elapsed")?;
        let peak = add[1].max(read[1]);
        for (target, [ns, rss]) in arms.iter_mut().zip([text, words]) {
            target.push([i as u64, first as u64, elapsed, peak, ns, rss]);
        }
    }
    let [text, words] = arms;
    Ok([
        choice::assess(&text).ok_or("fused_text")?,
        choice::assess(&words).ok_or("fused_binary")?,
    ])
}

fn route(scores: &[[Value; 2]]) -> Result<Value> {
    check(scores.len() == NAMES.len(), "fused_cases")?;
    let valid =
        [0, 1].map(|k| json!({"eligible":scores[1..].iter().all(|s|s[k]["eligible"]==true)}));
    let mut r = receipt::select("add_snapshot", MODES, &scores[0], &valid)?;
    let candidates = MODES.map(|mode| {
        let arm = usize::from(mode == 104);
        let lost = NAMES
            .iter()
            .zip(scores)
            .filter_map(|(&label, score)| (score[arm]["eligible"] != true).then_some(label))
            .collect::<Vec<_>>();
        let goals =
            ["speed_1000x", "memory_1000x"].map(|key| scores.iter().all(|s| s[arm][key] == true));
        json!([mode, lost, goals])
    });
    r["held_stages_and_1000x"] = json!(candidates);
    r["authority"] = json!([]);
    r["retry"] = false.into();
    Ok(r)
}

pub(super) fn replay(v: &Value) -> Result<Vec<Value>> {
    let [proof, neg, stages] = v.as_array().ok_or("fused_raw")?.as_slice() else {
        return Err("fused_raw".into());
    };
    check(
        *proof == hash(PROOF.1) && *neg == controls::atomic(None)?,
        "fused_controls",
    )?;
    let stages = stages
        .as_array()
        .filter(|v| v.len() == NAMES.len())
        .ok_or("fused_stages")?;
    let mut scores = Vec::new();
    let mut out = vec![
        json!([
            "fused",
            "contract",
            "prepared_input",
            "wtn.add+snapshot",
            "elapsed_sum_ns",
            "peak_process_max_B",
            "compile_separate",
            ["request_to_stdin_debug_ns", "76", "104_hex", "104_direct"],
            "equal_ack_rows_files",
            "pairs",
            PAIRS,
            "spread_max_bp",
            choice::LIMIT_BP,
            "rank_train",
            ["p95_ns", "peak_B", "mode"]
        ]),
        json!([
            "fused",
            "fields",
            "stage",
            "writes",
            "reads",
            "keys",
            "stdin_B",
            "compile_ns",
            "WTN",
            "76",
            "104",
            "raw",
            ["p50_ns", "p95_ns", "peak_B", "spread_bp_max"],
            ["floor_milli", "holds", "speed_memory_1000x"]
        ]),
        json!([
            "fused",
            "proof",
            PROOF.0,
            proof,
            "atomic",
            neg[2],
            "writers_winners",
            neg[4],
            "rejections_per_stage",
            neg[3]
        ]),
    ];
    for (i, (seed, task)) in run::cases()?.into_iter().enumerate() {
        let [id, prep, rows] = stages[i].as_array().ok_or("fused_stage")?.as_slice() else {
            return Err("fused_stage".into());
        };
        let case = run::Case::new(seed, task)?;
        let prepare: [u64; 3] = serde_json::from_value(prep.clone())?;
        check(
            case.identity == *id
                && !prepare.contains(&0)
                && case.input[1].len() < case.input[0].len(),
            "fused_identity",
        )?;
        let samples: Vec<Sample> = serde_json::from_value(rows.clone())?;
        let scores_for_stage = summarize(&samples)?;
        fn profile(metric: &Value) -> Result<Value> {
            let span = metric[0][5]
                .as_u64()
                .ok_or("fused_time")?
                .max(metric[1][5].as_u64().ok_or("fused_space")?);
            Ok(json!([metric[0][1], metric[0][2], metric[1][4], span]))
        }
        fn costs(m: &Value) -> Result<Value> {
            Ok(json!([
                profile(&m["candidate"])?,
                m["ratio_milli"],
                m["reasons"],
                [m["speed_1000x"], m["memory_1000x"]]
            ]))
        }
        let [a, b] = &scores_for_stage;
        out.push(json!([
            "fused",
            "pair",
            NAMES[i],
            id[6],
            id[7],
            id[8],
            id[9],
            prep,
            profile(&a["baseline"])?,
            costs(a)?,
            costs(b)?,
            format!("/ledger/raw/fused/2/{i}/2")
        ]));
        scores.push(scores_for_stage);
    }
    out.insert(0, json!(["fused", "route", route(&scores)?]));
    Ok(out)
}
