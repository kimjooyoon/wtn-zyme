use super::{
    PAIRS, Path, Result, Row, Task, Value, WARM, check, choice, hash, json, launch, receipt,
};
use std::process::Command;
use wtn_zyme::book::phase::QUERIES;
pub(in crate::native) mod commit;
pub(in crate::native) mod events;
mod fixture;
pub(in crate::native) mod layout;
mod lifecycle;
pub(in crate::native) mod matrix;
pub(in crate::native) mod pack;
pub(in crate::native) mod ranges;
pub(in crate::native) mod reduce;
pub(in crate::native) mod source;
pub(in crate::native) mod sparse;
pub(in crate::native) mod sweep;
pub(in crate::native) mod wire;
use fixture::Prepared;

pub(crate) const FILE: &str = "wtn-zyme/source/src/native/duel/phase.rs";
pub(super) const PROOF: (&str, &[u8]) = (
    "proof/ledger/phase_scan.smt2",
    include_bytes!("../../../../proof/ledger/phase_scan.smt2"),
);

fn control(bins: Option<(&Path, &Path, &Path)>) -> Result<Value> {
    let p = Prepared::new(7, 2)?;
    if let Some((wt, zy, meter)) = bins {
        p.task.run(wt, 0)?;
        p.task.run(zy, 72)?;
        p.task.run(wt, 1)?;
        p.run(zy, meter)?;
        p.indexed(zy, meter)?;
        let full = ["0", "65535"];
        p.deny(zy, true, false, &full, 19)?;
        p.deny(zy, false, true, &full, 31)?;
        p.deny(zy, false, false, &["1", "65535"], 18)?;
        p.deny(zy, false, false, &["0", "65534"], 18)?;
        p.deny(zy, false, false, &[], 27)?;
    }
    Ok(json!([
        hash(PROOF.1),
        hash(&serde_json::to_vec(&p.id)?),
        [19, 31, 18, 18, 27]
    ]))
}

pub(super) fn collect<const INDEXED: bool>(
    wt: &Path,
    zy: &Path,
    meter: &Path,
) -> Result<(Value, Value, Value, Value, Value)> {
    let proof = control(Some((wt, zy, meter)))?;
    let mut observed = Vec::new();
    let (mut series, packed, reduced) = pack::collect(wt, zy, meter, INDEXED, Some(&mut observed))?;
    let runs = ranges::append::<INDEXED>(wt, zy, meter, &mut series, Some(&mut observed))?;
    Ok((
        json!([proof, series]),
        packed,
        reduced,
        source::record(observed, wt, zy, meter)?,
        runs,
    ))
}

fn pairs(p: &Prepared, wt: &Path, zy: &Path, meter: &Path) -> Result<Vec<Row>> {
    measure(p, wt, zy, meter, None, None)
}

fn measure(
    p: &Prepared,
    wt: &Path,
    zy: &Path,
    meter: &Path,
    mut extra: Option<&mut Vec<[u64; 4]>>,
    observations: Option<&mut Vec<Value>>,
) -> Result<Vec<Row>> {
    let mut rows = Vec::with_capacity(PAIRS);
    let mut text = observations
        .as_ref()
        .map(|_| source::Trial::new(&p.task))
        .transpose()?;
    for j in 0..WARM + PAIRS {
        let order = (j + WARM) % 2;
        if let Some(t) = &mut text
            && order == 1
        {
            t.time(&p.task, zy, meter)?;
        }
        let mut third = None;
        if extra.is_some() && order != 0 {
            third = Some(p.indexed(zy, meter)?);
        }
        let ([a, b], [c, d]) = if order == 0 {
            (p.task.run(wt, 1)?, p.run(zy, meter)?)
        } else {
            let next = p.run(zy, meter)?;
            (p.task.run(wt, 1)?, next)
        };
        if extra.is_some() && order == 0 {
            third = Some(p.indexed(zy, meter)?);
        }
        if let Some(t) = &mut text
            && order == 0
        {
            t.time(&p.task, zy, meter)?;
        }
        if j >= WARM {
            rows.push([(j - WARM) as u64, order as u64, a, b, c, d]);
            if let (Some(points), Some([ns, peak])) = (&mut extra, third) {
                points.push([(j - WARM) as u64, order as u64, ns, peak]);
            }
        }
    }
    if let (Some(trial), Some(dest)) = (text, observations) {
        dest.push(trial.finish(p, &rows)?);
    }
    Ok(rows)
}

fn outcome(train: bool, holdout: bool) -> &'static str {
    match (train, holdout) {
        (false, _) => "train",
        (true, false) => "holdout",
        (true, true) => "validated",
    }
}

pub(in crate::native::duel) fn route(op: u64, fallback: &str, results: &[Value]) -> Value {
    let decision = outcome(
        results[0]["eligible"] == true,
        results[1]["eligible"] == true,
    );
    let accepted = decision == "validated";
    let claim = |key: &str| accepted && results.iter().all(|v| v[key] == true);
    json!({"selected":accepted.then_some(op),"fallback":fallback,
        "decision":decision,"speed_1000x":claim("speed_1000x"),"memory_1000x":claim("memory_1000x"),
        "dispatch":false,"authority":[],"retry":false,"promote":false})
}

fn choose(name: &str, results: &[Value]) -> Value {
    json!(["phase", name, "route", route(112, "wtn.snapshot", results)])
}

pub(super) fn suite(wt: &Path, zy: &Path, meter: &Path, heap: &Path) -> Result<Value> {
    let (mut phase, packed, reduced, text, runs) = collect::<true>(wt, zy, meter)?;
    let records = phase.as_array_mut().ok_or("phase_series")?;
    records.push(commit::collect(wt, zy, meter)?);
    records.push(events::collect(wt, zy, meter, Some(heap))?);
    records.push(layout::collect(wt, zy, meter, heap)?);
    let wire = wire::collect(heap, &packed)?;
    records.extend([packed, wire, reduced]);
    records.push(sweep::collect(wt, zy, meter)?);
    let [batch, program, ingest] = sweep::program::dual(wt, zy, meter)?;
    records.extend([batch, program]);
    records.push(sweep::cursor::collect(heap)?);
    records.push(sweep::lowering::collect(heap)?);
    records.push(sweep::minimize::collect(heap)?);
    let [edits, refresh] = sweep::patch::collect(heap)?;
    records.push(edits);
    records.push(matrix::collect(wt, zy, meter)?);
    records.extend([ingest, refresh, text, runs]);
    Ok(phase)
}

pub(super) fn replay(v: &Value) -> Result<Vec<Value>> {
    check(
        v.as_array().is_some_and(|a| matches!(a.len(), 2..=20)) && v[0] == control(None)?,
        "phase_control",
    )?;
    let series = v[1].as_array().ok_or("phase_series")?;
    check(series.len() == QUERIES.len() * 2, "phase_cases")?;
    let mut pages = vec![
        json!([
            "phase",
            "summary",
            ["wtn.snapshot", 112],
            "prepared_frame",
            "warm_files_cold_process",
            PAIRS,
            WARM,
            choice::LIMIT_BP,
            PROOF.0,
            v[0],
            "plan-observations.json#/ledger/raw/phase/1"
        ]),
        json!([
            "phase",
            "layout",
            [
                "positions",
                "visits",
                "stdin_B",
                "request_B",
                "frame_B",
                "seal_and_bounds_chars",
                "stdout_B",
                "compile_ns"
            ],
            ["wtn", "zyme"],
            ["min", "p50", "p95", "p99", "max", "spread_bp"],
            "worst_ratio_milli"
        ]),
    ];
    for (i, name) in QUERIES.into_iter().enumerate() {
        let mut pair = Vec::new();
        for (trial, part) in ["train", "holdout"].into_iter().enumerate() {
            let k = i * 2 + trial;
            let r = &series[k];
            let p = Prepared::new(1 << i, trial)?;
            check(
                r.as_array().is_some_and(|a| a.len() == 3)
                    && r[0] == hash(&serde_json::to_vec(&p.id)?)
                    && r[1].as_u64().is_some_and(|n| n > 0)
                    && r[2].as_array().is_some_and(|a| a.len() == PAIRS),
                "phase_binding",
            )?;
            let rows: Vec<Row> = serde_json::from_value(r[2].clone())?;
            let m = choice::assess(&rows).ok_or("phase_reading")?;
            pages.push(json!([
                "phase",
                name,
                part,
                k,
                r[0],
                [
                    p.id[0][1],
                    p.id[0][2],
                    p.task.reads.len(),
                    p.request_bytes,
                    p.frame.len(),
                    p.tag.len() + 6,
                    p.task.answers.len(),
                    r[1]
                ]
            ]));
            for j in 0..2 {
                pages.push(json!([
                    "phase",
                    name,
                    part,
                    m["metrics"][j],
                    m["baseline"][j],
                    m["candidate"][j],
                    m["ratio_milli"][j]
                ]));
            }
            pages.push(json!([
                "phase",
                name,
                part,
                "eligible",
                m["eligible"],
                m["reasons"]
            ]));
            pair.push(m);
        }
        pages.push(choose(name, &pair));
    }
    if let Some(series) = v.get(2) {
        pages.extend(commit::replay(series)?);
    }
    if let Some(series) = v.get(3) {
        pages.extend(events::replay(series)?);
    }
    if let Some(v) = v.get(4) {
        pages.extend(layout::replay(v)?);
    }
    if let Some(v) = v.get(5) {
        pages.extend(pack::replay(v, &series[..2])?);
    }
    if let Some(w) = v.get(6) {
        pages.extend(wire::replay(w, &v[4][1], &v[5])?);
    }
    if let Some(extra) = v.get(7) {
        if let Some(sweep) = v.get(8) {
            pages.extend(reduce::replay(extra, &series[..2], &v[2][1])?);
            pages.extend(sweep::replay(sweep, &v[2][1])?);
            if let Some(batch) = v.get(9) {
                check(
                    sweep[0] == self::sweep::header(),
                    "phase_batch_sweep_version",
                )?;
                pages.extend(self::sweep::verify(batch, &v[2][1], true)?);
                if let Some(program) = v.get(10) {
                    pages.extend(self::sweep::program::replay(batch, program, &v[2][1])?);
                    if let Some(record) = v.get(16) {
                        pages.extend(sweep::ingest::replay(record, program)?);
                    }
                    if let Some(record) = v.get(15) {
                        pages.extend(matrix::replay(record)?);
                    }
                    if let Some(raw) = v.get(14) {
                        let edits = self::sweep::patch::replay(raw, &v[4][1], Some(program))?;
                        let extra = v
                            .get(17)
                            .map(|fresh| self::sweep::refresh::replay(fresh, raw, &edits))
                            .transpose()?;
                        pages.extend(edits);
                        pages.extend(extra.into_iter().flatten());
                    }
                    if let Some(record) = v.get(13) {
                        pages.extend(self::sweep::minimize::replay(
                            record,
                            &v[4][1],
                            Some(program),
                        )?);
                    }
                    if let Some(lower) = v.get(12) {
                        pages.extend(self::sweep::lowering::replay(
                            lower,
                            &v[4][1],
                            Some(program),
                        )?);
                    }
                    if let Some(cursor) = v.get(11) {
                        pages.extend(self::sweep::cursor::replay(
                            cursor,
                            &v[4][1],
                            Some(program),
                        )?);
                    }
                }
            }
        } else {
            pages.extend(reduce::previous(extra, &series[..2], &v[2][1])?);
        }
    }
    if let Some(raw) = v.get(18) {
        pages.extend(source::replay(raw, series)?)
    }
    if let Some(raw) = v.get(19) {
        pages.extend(ranges::replay(raw, series)?)
    }
    Ok(pages)
}

pub(in crate::native) fn probe() -> Result<Value> {
    super::rules::prove()?;
    let (raw, packed, _, text, _) = collect::<false>(
        &super::path("WTN")?,
        &super::path("ZYME_BRIDGE")?,
        &super::path("ZYME_METER")?,
    )?;
    let extra = pack::replay(&packed, &raw[1].as_array().ok_or("phase_series")?[..2])?;
    Ok(
        json!({"source_pages":source::replay(&text,raw[1].as_array().ok_or("phase_series")?)?,"source":text,"pages":replay(&raw)?,"raw":raw,"phase_pack":extra,"packed":packed,"authority":[],"dispatch":false,"promote":false}),
    )
}

#[cfg(test)]
mod tests;
