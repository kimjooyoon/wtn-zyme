use crate::native::duel::{self, columns::samples};
use crate::{Result, hash};
use serde_json::{Value as V, json};
use std::{collections::BTreeSet, fs, io::Read};

#[cfg(test)]
#[path = "gate_tests.rs"]
mod tests;

fn first() -> [(&'static str, &'static str, u64); 10] {
    crate::plan::STAGES[0]
        .checks
        .map(|(key, op, n, _)| (key, op, n))
}

fn check(ok: bool) -> Result<()> {
    if !ok {
        return Err("gate".into());
    }
    Ok(())
}
pub(crate) fn read(path: &str, max: u64) -> Result<Vec<u8>> {
    let meta = fs::symlink_metadata(path)?;
    check(meta.is_file() && meta.len() <= max)?;
    let mut bytes = Vec::new();
    fs::File::open(path)?
        .take(max + 1)
        .read_to_end(&mut bytes)?;
    check(bytes.len() as u64 == meta.len())?;
    Ok(bytes)
}
fn text(v: &V) -> Result<&str> {
    let s = v.as_str().ok_or("text")?;
    check(!s.is_empty() && s.len() <= 192 && s.bytes().all(|b| b.is_ascii_graphic()))?;
    Ok(s)
}
fn number(v: &V) -> Result<u64> {
    v.as_u64().ok_or_else(|| "integer".into())
}
fn array(v: &V) -> Result<&[V]> {
    v.as_array()
        .map(Vec::as_slice)
        .ok_or_else(|| "array".into())
}
fn set(v: &V) -> Result<BTreeSet<&str>> {
    let mut ids = BTreeSet::new();
    for name in array(v)? {
        check(ids.insert(text(name)?))?;
    }
    Ok(ids)
}
fn meet(n: u64, op: &str, limit: u64) -> Result<bool> {
    Ok(match op {
        "eq" => n == limit,
        "le" => n <= limit,
        "ge" => n >= limit,
        _ => return Err("op".into()),
    })
}

mod binding;
use binding::{Bound, bind};

pub(crate) fn evaluate(
    source: &[u8],
    plan: &[u8],
    run: u64,
    attempt: u64,
    evidence: Option<&[u8]>,
) -> Result<V> {
    capture(source, plan, run, attempt, evidence, None)
}

pub(crate) fn capture(
    source: &[u8],
    plan: &[u8],
    run: u64,
    attempt: u64,
    evidence: Option<&[u8]>,
    samples: Option<&mut samples::Index>,
) -> Result<V> {
    assess(bind(source, plan, run, attempt)?, evidence, samples)
}

fn assess(
    bound: Bound,
    evidence: Option<&[u8]>,
    samples: Option<&mut samples::Index>,
) -> Result<V> {
    let Bound {
        graph,
        plan: p,
        binding: mut out,
    } = bound;
    let decisions = graph["files"]
        .get(samples::decision::ledger::FILE)
        .is_some();
    let mut values = std::collections::BTreeMap::new();
    let mut targets = None;
    let mut trials = Vec::new();
    if let Some(raw) = evidence {
        let e = crate::record::record(raw)?;
        check(
            e["binding"] == out
                && e.as_object().is_some_and(|m| {
                    m.keys().all(|key| {
                        matches!(key.as_str(), "binding" | "rows" | "batches" | "ledger")
                    })
                }),
        )?;
        if let Some(batches) = e.get("batches") {
            targets = Some(crate::plan::reduce(batches)?);
        }
        let rows = array(&e["rows"])?;
        if let Some(proof) = e.get("ledger") {
            (out["ledger"], trials) = duel::replay(&graph, &out, proof, rows)?;
            samples::attach(samples, &trials, &proof["raw"], &out["ledger"], decisions)?;
        }
        check((targets.is_some() || !rows.is_empty()) && rows.len() <= 90)?;
        for row in rows {
            check(array(row)?.len() == 4)?;
            let id = number(&row[0])?;
            let key = text(&row[1])?.to_owned();
            let unit = text(&row[3])?.to_owned();
            check(id > 10 && values.insert((id, key), (number(&row[2])?, unit)).is_none())?;
        }
        out["observations"] = hash(raw).into();
    }
    let result = crate::plan::assessed(&p, &graph, targets.as_ref(), trials, out.get("ledger"))?;
    let mut current = set(&p["current"])?;
    let done = set(&result["verified"])?;
    if !done.is_empty() {
        for id in crate::plan::families() {
            if crate::plan::family_done(id, |k| done.contains(k)) {
                current.insert(id);
            }
        }
    }
    let stages = array(&p["stages"])?;
    check(stages.len() == 10)?;
    let mut results = Vec::new();
    let mut progress = 0u64;
    let mut passed = 0usize;
    let mut scheduled = Vec::new();
    for (i, stage) in stages.iter().enumerate() {
        let id = 10 * (i as u64 + 1);
        let rows = array(&stage["checks"])?;
        check(stage["id"] == id && rows.len() == 10)?;
        let mut names = BTreeSet::new();
        let mut missing = Vec::new();
        let mut failed = Vec::new();
        for row in rows {
            check(array(row)?.len() == 4)?;
            let (metric, op, limit, unit) = (
                text(&row[0])?,
                text(&row[1])?,
                number(&row[2])?,
                text(&row[3])?,
            );
            check(names.insert(metric) && matches!(op, "eq" | "ge" | "le"))?;
            let observed = if id == 10 {
                check(first().contains(&(metric, op, limit)))?;
                Some(number(&p["observed"][metric])?)
            } else if let Some((v, u)) = values.remove(&(id, metric.to_owned())) {
                check(unit == u)?;
                Some(v)
            } else {
                None
            };
            match observed {
                Some(value) if !meet(value, op, limit)? => {
                    failed.push(json!([metric, value, op, limit, unit]))
                }
                None => missing.push(metric),
                _ => {}
            }
        }
        let features = set(&stage["features"])?;
        let requires = set(&stage["requires"])?;
        let blocked: Vec<_> = features
            .union(&requires)
            .filter(|name| !current.contains(**name))
            .collect();
        let ok = blocked.is_empty() && missing.is_empty() && failed.is_empty();
        let n = rows.len() - missing.len() - failed.len();
        if ok && progress + 10 == id {
            progress = id;
            scheduled.push(id)
        }
        passed += n;
        results.push(
            json!({"id":id,"ok":ok,"passed":n,"blocked":blocked,"missing":missing,"failed":failed}),
        );
    }
    check(values.is_empty())?;
    out["stages"] = results.into();
    out["passed"] = passed.into();
    out["readiness"] = progress.into();
    out["ready"] = (progress >= 10).into();
    let required = array(&result["domains_due"])?;
    out["qualified"] = json!(
        progress >= 10
            && result["rejected"] == json!({})
            && array(&out["stages"])?
                .iter()
                .all(|s| s["failed"] == json!([])
                    && (!required.contains(&s["id"]) || s["ok"] == true))
    );
    out["ready_stages"] = scheduled.into();
    out["next_check"] = (progress < 100).then_some(progress + 10).into();
    out.as_object_mut()
        .ok_or("gate")?
        .extend(result.as_object().ok_or("result")?.clone());
    if progress < 10 {
        out["run_stages"] = json!([])
    }
    Ok(out)
}

pub(crate) fn exact(g: &crate::Graph, plan: &[u8]) -> Result<()> {
    crate::plan::validate()?;
    check(g.data.nodes.contains(&crate::plan::catalog().anchor))?;
    let policy = crate::plan::policy();
    let supplied: V = serde_json::from_slice(plan)?;
    check(
        supplied["stages"] == json!(policy)
            && supplied["policy"] == hash(&serde_json::to_vec(&policy)?)
            && supplied["current"] == json!(g.inventory.live.keys().collect::<Vec<_>>()),
    )?;
    let mut expected = g.plan();
    expected["observed"] = supplied["observed"].clone();
    expected["ready"] = supplied["ready"].clone();
    check(expected == supplied)
}

pub fn attach(
    g: &mut crate::Graph,
    source_path: &str,
    dir: &str,
    digest: &str,
    report: Option<&str>,
) -> Result<()> {
    let load = |file: &str, max| {
        read(
            std::path::Path::new(dir)
                .join(file)
                .to_str()
                .ok_or("path")?,
            max,
        )
    };
    let raw = load("gate.json", 2 << 20)?;
    check(hash(&raw) == digest)?;
    let gate: V = serde_json::from_slice(&raw)?;
    let source = read(source_path, 8 << 20)?;
    let plan = load("plan.json", 2 << 20)?;
    exact(g, &plan)?;
    let extra = if gate.get("observations").is_some() {
        Some(load("plan-observations.json", 8 << 20)?)
    } else {
        None
    };
    let run = number(&gate["run"])?;
    let mut paired = samples::Index::default();
    let replay = capture(
        &source,
        &plan,
        run,
        number(&gate["attempt"])?,
        extra.as_deref(),
        Some(&mut paired),
    )?;
    check(
        g.epoch == hash(&source)
            && run > 0
            && replay == gate
            && gate["ready"] == true
            && gate["qualified"] == true
            && gate["rejected"] == json!({}),
    )?;
    check(!g.data.files.contains(duel::GATHER_FILE) || gate.get("ledger").is_some())?;
    bind_review(g, &gate, digest)?;
    g.paired = paired;
    if let Some(pin) = report {
        crate::report::attach(g, &gate, &load("report.json", 65536)?, pin)?;
    }
    Ok(())
}

pub(crate) fn bind_review(g: &mut crate::Graph, gate: &V, digest: &str) -> Result<()> {
    check(g.review.is_none() && gate["graph"] == g.epoch)?;
    if let Some(rows) = gate.get("ledger") {
        check(rows[0][0] == "source" && rows[0][1][0] == g.epoch)?;
    }
    let node = format!("evidence/{digest}");
    g.data.nodes.insert(node.clone());
    g.data.link(&crate::plan::catalog().anchor, "review", &node);
    if let Some(series) = gate.get("ledger") {
        crate::plan::bind_trials(g, gate, &node)?;
        g.ledger = Some(series.clone());
        g.data.link("plan/50", "observed_on", &node);
        duel::link_ledger(g, &node);
    }
    for id in set(&gate["verified"])? {
        check(
            g.inventory.live.contains_key(id)
                && g.data
                    .edges
                    .remove(&(id.into(), "state".into(), "state/in_progress".into())),
        )?;
        g.inventory.verified.insert(id.to_owned());
        g.inventory
            .observed
            .insert(id.to_owned(), gate["effects"][id].clone());
        g.data.nodes.insert("state/done".into());
        g.data.link(id, "state", "state/done");
        g.data.link(id, "verified_by", &node);
    }
    g.review = Some(crate::Review {
        source: g.epoch.clone(),
        digest: digest.to_owned(),
    });
    g.epoch = hash(format!("{}:{}", g.epoch, digest).as_bytes());
    Ok(())
}

pub(crate) fn packed(
    source: &[u8],
    plan: &[u8],
    run: u64,
    attempt: u64,
    raw: &[u8],
) -> Result<(V, Vec<u8>)> {
    let bound = bind(source, plan, run, attempt)?;
    let bytes = bound.pack(raw)?;
    let verdict = assess(bound, Some(&bytes), None)?;
    Ok((verdict, bytes))
}

pub fn entry(args: &[String], packing: bool) -> Result<()> {
    check(matches!(args.len(), 4 | 5))?;
    let source = read(&args[0], 8 << 20)?;
    let plan = read(&args[1], 2 << 20)?;
    let g = crate::replay::decode(&source, &hash(&source))?;
    exact(&g, &plan)?;
    let run = args[2].parse::<u64>()?;
    let attempt = args[3].parse::<u64>()?;
    let extra = args.get(4).map(|s| read(s, 8 << 20)).transpose()?;
    if packing {
        let raw = extra.as_deref().ok_or("samples")?;
        let (_, bytes) = packed(&source, &plan, run, attempt, raw)?;
        std::io::Write::write_all(&mut std::io::stdout().lock(), &bytes)?;
        return Ok(());
    }
    let answer = evaluate(&source, &plan, run, attempt, extra.as_deref())?;
    println!("{answer}");
    Ok(())
}
