use crate::{Result, hash, native::duel};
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

fn bind(source: &[u8], plan: &[u8], run: u64, attempt: u64) -> Result<(V, V)> {
    let g: V = serde_json::from_slice(source)?;
    let p: V = serde_json::from_slice(plan)?;
    check(
        attempt > 0
            && g["v"] == 1
            && g["ok"] == true
            && g["hold"] == json!([])
            && p["v"] == 1
            && p["graph"] == hash(source),
    )?;
    let repo = g["repo"].as_object().ok_or("repo")?;
    check(!repo.is_empty() && repo.len() == p["repo"].as_object().ok_or("pins")?.len())?;
    for (k, row) in repo {
        let rev = text(&row[0])?;
        check(
            p["repo"][k] == rev
                && matches!(rev.len(), 40 | 64)
                && rev.bytes().all(|b| b.is_ascii_hexdigit()),
        )?;
    }
    let current = set(&p["current"])?;
    let planned = set(&p["targets"])?;
    check(!current.is_empty() && !planned.is_empty())?;
    let mut union = BTreeSet::new();
    for s in array(&p["stages"])? {
        let ids = set(&s["features"])?;
        check(ids.contains(text(&s["feature"])?))?;
        union.extend(ids);
    }
    check(union == set(&p["families"])?)?;
    let counts = &p["counts"];
    check(
        counts["current"] == current.len()
            && counts["targets"] == planned.len()
            && counts["planned"] == planned.difference(&current).count()
            && counts["in_progress"] == planned.intersection(&current).count()
            && counts["done"] == 0
            && counts["total"] == current.union(&planned).count()
            && counts["remaining"] == planned.len(),
    )?;
    let observed = p["observed"].as_object().ok_or("observed")?;
    check(observed.len() == first().len() && observed.get("repos") == Some(&json!(repo.len())))?;
    for (name, _, _) in first() {
        let _ = number(observed.get(name).ok_or("sample")?)?;
    }
    let out = json!({"v":1,"policy":hash(&serde_json::to_vec(&p["stages"])?),"graph":p["graph"],"plan":hash(plan),"repo":p["repo"],"run":run,"attempt":attempt});
    Ok((p, out))
}

pub(crate) fn evaluate(
    source: &[u8],
    plan: &[u8],
    run: u64,
    attempt: u64,
    evidence: Option<&[u8]>,
) -> Result<V> {
    let (p, mut out) = bind(source, plan, run, attempt)?;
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
            (out["ledger"], trials) =
                crate::native::duel::replay(source, run, attempt, proof, rows)?;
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
    let graph: V = serde_json::from_slice(source)?;
    let result = crate::plan::assessed(&p, &graph, targets.as_ref(), trials)?;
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
    let replay = evaluate(
        &source,
        &plan,
        run,
        number(&gate["attempt"])?,
        extra.as_deref(),
    )?;
    check(
        g.epoch == hash(&source)
            && run > 0
            && replay == gate
            && gate["ready"] == true
            && gate["qualified"] == true
            && gate["rejected"] == json!({}),
    )?;
    check(
        !g.data.files.contains(crate::native::duel::GATHER_FILE) || gate.get("ledger").is_some(),
    )?;
    bind_review(g, &gate, digest)?;
    if let Some(pin) = report {
        crate::report::attach(g, &gate, &load("report.json", 65536)?, pin)?;
    }
    Ok(())
}

pub(crate) fn bind_review(g: &mut crate::Graph, gate: &V, digest: &str) -> Result<()> {
    let node = format!("evidence/{digest}");
    g.data.nodes.insert(node.clone());
    g.data.link(&crate::plan::catalog().anchor, "review", &node);
    if let Some(series) = gate.get("ledger") {
        crate::plan::bind_trials(g, gate, &node)?;
        g.ledger = Some(series.clone());
        g.data.link("plan/50", "observed_on", &node);
        for (id, file) in [
            (duel::REVIEW_ID, duel::REVIEW_FILE),
            (duel::GATHER_ID, duel::GATHER_FILE),
            ("wtn-zyme#scatter_reads", duel::SCATTER_FILE),
            ("wtn-zyme#wtn_snapshot_scatter", duel::SCATTER_FILE),
            ("wtn-zyme#scatter_costs", duel::SHORT_FILE),
        ] {
            if g.data.files.contains(file) {
                g.data.link(id, "observed_on", &node);
                g.data.link(&node, "measured_by", file);
            }
        }
        for path in [
            "ci/ledger-pairs.sh",
            "source/src/native/duel/scale.rs",
            "source/src/native/duel/scale/build.rs",
            "proof/ledger/scale.smt2",
            "proof/ledger/scatter.smt2",
            "bridge/src/native/matched/scatter.rs",
            "src/book/scatter.rs",
            "bridge/src/native/matched.rs",
            "bridge/src/native/matched/fold/gather.rs",
            "src/book/held.rs",
            "source/src/native/duel.rs",
        ] {
            let file = format!("wtn-zyme/{path}");
            if g.data.files.contains(&file) {
                g.data.link(&node, "measured_by", &file);
            }
        }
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
    g.epoch = hash(format!("{}:{}", g.epoch, digest).as_bytes());
    Ok(())
}

pub fn entry(args: &[String], pack: bool) -> Result<()> {
    check(matches!(args.len(), 4 | 5))?;
    let source = read(&args[0], 8 << 20)?;
    let plan = read(&args[1], 2 << 20)?;
    let g = crate::replay::load(std::path::Path::new(&args[0]), &hash(&source))?;
    exact(&g, &plan)?;
    let run = args[2].parse::<u64>()?;
    let attempt = args[3].parse::<u64>()?;
    let extra = args.get(4).map(|s| read(s, 8 << 20)).transpose()?;
    if pack {
        let v = crate::record::record(extra.as_deref().ok_or("samples")?)?;
        check(
            matches!(array(&v)?.len(), 3 | 4)
                && v[0] == json!([g.epoch, run, attempt, crate::plan::catalog().anchor]),
        )?;
        let (_, binding) = bind(&source, &plan, run, attempt)?;
        let mut e = json!({"binding":binding,"rows":v[1]});
        if let Some(receipt) = v.get(3) {
            e["ledger"] = receipt.clone();
        }
        if !array(&v[2])?.is_empty() {
            e["batches"] = v[2].clone()
        }
        let bytes = serde_json::to_vec(&e)?;
        check(bytes.len() < 8 << 20)?;
        evaluate(&source, &plan, run, attempt, Some(&bytes))?;
        println!("{e}");
        return Ok(());
    }
    let answer = evaluate(&source, &plan, run, attempt, extra.as_deref())?;
    println!("{answer}");
    Ok(())
}
