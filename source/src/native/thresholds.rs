use crate::{Result, Value, json};
use std::collections::BTreeSet;

type Ids<'a> = BTreeSet<&'a str>;

fn array<'a>(v: &'a Value, key: &'static str) -> Result<&'a [Value]> {
    Ok(v.get(key).and_then(Value::as_array).ok_or(key)?)
}

fn count(v: &Value, key: &'static str) -> Result<usize> {
    Ok(v.get(key)
        .and_then(Value::as_u64)
        .and_then(|n| usize::try_from(n).ok())
        .ok_or(key)?)
}

fn name<'a>(v: &'a Value, key: &'static str) -> Result<&'a str> {
    Ok(v.as_str().filter(|s| !s.is_empty()).ok_or(key)?)
}

fn ids<'a>(v: &'a Value, key: &'static str) -> Result<Ids<'a>> {
    let mut set = Ids::new();
    for row in array(v, key)? {
        if !set.insert(name(row, key)?) {
            return Err(key.into());
        }
    }
    Ok(set)
}

fn inventory(plan: &Value) -> Result<Vec<&str>> {
    let targets = ids(plan, "targets")?;
    let mut backlog = Ids::new();
    for task in array(plan, "backlog")? {
        if !backlog.insert(name(task.get("id").ok_or("id")?, "id")?) {
            return Err("backlog".into());
        }
    }
    if targets.is_empty() || backlog != targets {
        return Err("targets".into());
    }
    let mut order = Vec::with_capacity(targets.len());
    for item in array(plan, "sequence")? {
        let id = name(item, "sequence")?;
        if !backlog.remove(id) {
            return Err("sequence".into());
        }
        order.push(id);
    }
    if !backlog.is_empty() {
        return Err("sequence".into());
    }
    let mut families = ids(plan, "families")?;
    let spec = plan.get("spec").and_then(Value::as_object).ok_or("spec")?;
    if spec.len() != families.len() {
        return Err("spec".into());
    }
    for workflow in array(plan, "workflows")? {
        let row = workflow
            .get(6)
            .and_then(Value::as_array)
            .ok_or("workflow")?;
        for item in row {
            if !families.remove(name(item, "family")?) {
                return Err("family".into());
            }
        }
    }
    if !families.is_empty() {
        return Err("workflows".into());
    }
    Ok(order)
}

fn stages(gate: &Value, k: usize) -> Result<()> {
    let steps: Vec<_> = (1..=k).map(|i| i * 10).collect();
    if gate.get("run_stages") != Some(&json!(steps)) {
        return Err("run_stages".into());
    }
    let rows = array(gate, "stages")?;
    if rows.len() != 10 || rows.first().and_then(|s| s.get("ok")) != Some(&Value::Bool(true)) {
        return Err("stages".into());
    }
    for (i, stage) in rows.iter().enumerate() {
        if stage.get("ok").and_then(Value::as_bool).is_none()
            || stage.get("id").is_some_and(|id| *id != 10 * (i + 1))
        {
            return Err("stage".into());
        }
    }
    let mut seen = BTreeSet::new();
    for value in array(gate, "domains_due")? {
        let step = value.as_u64().ok_or("domain")?;
        if !(10..=100).contains(&step) || !step.is_multiple_of(10) || !seen.insert(step) {
            return Err("domain".into());
        }
        let stage = rows.get((step / 10 - 1) as usize).ok_or("stage")?;
        if stage.get("ok") != Some(&Value::Bool(true)) {
            return Err("stage_ok".into());
        }
    }
    Ok(())
}

fn evidence(gate: &Value, verified: &Ids<'_>, k: usize) -> Result<()> {
    let effects = gate
        .get("effects")
        .and_then(Value::as_object)
        .ok_or("effects")?;
    if effects.len() != verified.len() {
        return Err("effects".into());
    }
    for id in verified {
        let effect = effects.get(*id).ok_or("effect")?;
        if !effect.is_object() || (k > 0 && ids(effect, "lower")?.is_empty()) {
            return Err("lower".into());
        }
    }
    if gate.get("rejected") != Some(&json!({})) {
        return Err("rejected".into());
    }
    Ok(())
}

fn window(
    gate: &Value,
    order: &[&str],
    current: &Ids<'_>,
    verified: &Ids<'_>,
    k: usize,
) -> Result<()> {
    let n = order.len();
    let cuts: Vec<_> = (1..=10)
        .map(|i| n.checked_mul(i).map(|v| v.div_ceil(10)).ok_or("threshold"))
        .collect::<std::result::Result<_, _>>()?;
    if gate.get("thresholds") != Some(&json!(cuts)) {
        return Err("thresholds".into());
    }
    let done = verified.len();
    let outside = count(gate, "outside")?;
    let mut base = 0;
    for &cut in cuts.get(..k).ok_or("progress")? {
        let prefix = order.get(base..cut).ok_or("cut")?;
        if done < cut || prefix.iter().any(|id| !verified.contains(*id)) {
            return Err("prefix".into());
        }
        base = cut;
    }
    let w = gate.get("window").ok_or("window")?;
    let needed = gate.get("needed").ok_or("needed")?;
    if k == 10 {
        if !w.is_null() || !needed.is_null() || done != n || outside != 0 {
            return Err("complete".into());
        }
        return Ok(());
    }
    let end = *cuts.get(k).ok_or("end")?;
    let batch = order.get(base..end).ok_or("batch")?;
    let planned = batch.iter().filter(|id| !current.contains(**id)).count();
    let missing = batch.iter().filter(|id| !verified.contains(**id)).count();
    let passed = batch.len() - missing;
    if w.get("ranks") != Some(&json!([base + 1, end]))
        || count(w, "planned")? != planned
        || missing == 0
        || *needed != missing
        || planned.checked_add(count(w, "in_progress")?) != Some(missing)
        || count(w, "done")? != passed
        || outside.checked_add(base + passed) != Some(done)
    {
        return Err("window".into());
    }
    Ok(())
}

pub(super) fn verify(plan: &Value, gate: &Value, pin: &str) -> Result<()> {
    if gate.get("graph").and_then(Value::as_str) != Some(pin) {
        return Err("graph".into());
    }
    if gate.get("ready") != Some(&Value::Bool(true))
        || gate.get("qualified") != Some(&Value::Bool(true))
        || count(gate, "readiness")? < 10
    {
        return Err("ready".into());
    }
    if plan.pointer("/completion/strict_drop_bp_exclusive") != Some(&json!(300)) {
        return Err("strict_drop".into());
    }
    let progress = count(gate, "progress")?;
    if progress > 100 || !progress.is_multiple_of(10) {
        return Err("progress".into());
    }
    let k = progress / 10;
    let order = inventory(plan)?;
    let current = ids(plan, "current")?;
    let verified = ids(gate, "verified")?;
    let states = gate.get("states").ok_or("states")?;
    let planned = count(states, "planned")?;
    let active = count(states, "in_progress")?;
    let done = count(states, "done")?;
    if states.as_object().map(|s| s.len()) != Some(3)
        || count(gate, "targets")? != order.len()
        || planned
            .checked_add(active)
            .and_then(|v| v.checked_add(done))
            != Some(order.len())
        || done != verified.len()
        || done != count(gate, "done")?
    {
        return Err("states".into());
    }
    if !verified.is_subset(&current)
        || order.iter().filter(|id| verified.contains(**id)).count() != verified.len()
    {
        return Err("verified".into());
    }
    stages(gate, k)?;
    evidence(gate, &verified, k)?;
    window(gate, &order, &current, &verified, k)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> (Value, Value) {
        let plan = json!({
            "completion":{"strict_drop_bp_exclusive":300},
            "targets":["c","a","b"],"sequence":["a","b","c"],
            "current":["a","c","other"],"backlog":[{"id":"a"},{"id":"c"},{"id":"b"}],
            "spec":{"f":{}},"families":["f"],"workflows":[["w","g","i","d","h","m",["f"]]]
        });
        let stages: Vec<_> = (1..=10)
            .map(|i| json!({"id":i*10,"ok":i==1 || i==8}))
            .collect();
        let gate = json!({
            "graph":"pin","ready":true,"qualified":true,"readiness":10,
            "progress":30,"targets":3,"states":{"planned":1,"in_progress":0,"done":2},
            "thresholds":[1,1,1,2,2,2,3,3,3,3],"done":2,"outside":1,"needed":1,
            "window":{"ranks":[2,2],"planned":1,"in_progress":0,"done":0},
            "effects":{"a":{"lower":["calls"]},"c":{"lower":["input_bytes"]}},
            "verified":["c","a"],"rejected":{},"run_stages":[10,20,30],
            "stages":stages,"domains_due":[10,80]
        });
        (plan, gate)
    }

    #[test]
    fn repeated_cuts_and_outside_credit() {
        let (mut p, mut g) = sample();
        verify(&p, &g, "pin").unwrap();
        assert!(verify(&p, &g, "wrong").is_err());
        p["sequence"] = json!(["b", "a", "c"]);
        assert_eq!(verify(&p, &g, "pin").unwrap_err().to_string(), "prefix");
        p["sequence"] = json!(["a", "b", "c"]);
        p["current"] = p["targets"].clone();
        g["states"] = json!({"planned":0,"in_progress":1,"done":2});
        g["window"] = json!({"ranks":[2,2],"planned":0,"in_progress":1,"done":0});
        verify(&p, &g, "pin").unwrap();
    }

    #[test]
    fn first_and_last_windows() {
        let (mut p, mut g) = sample();
        g["progress"] = json!(0);
        g["run_stages"] = json!([]);
        g["verified"] = json!(["c"]);
        g["effects"] = json!({"c":{"lower":["calls"]}});
        g["states"] = json!({"planned":1,"in_progress":1,"done":1});
        g["done"] = json!(1);
        g["window"] = json!({"ranks":[1,1],"planned":0,"in_progress":1,"done":0});
        verify(&p, &g, "pin").unwrap();
        p["current"] = p["targets"].clone();
        g["progress"] = json!(100);
        g["run_stages"] = json!([10, 20, 30, 40, 50, 60, 70, 80, 90, 100]);
        g["verified"] = p["targets"].clone();
        g["effects"]["a"] = json!({"lower":["calls"]});
        g["effects"]["b"] = json!({"lower":["peak_bytes"]});
        g["done"] = json!(3);
        g["states"] = json!({"planned":0,"in_progress":0,"done":3});
        g["outside"] = json!(0);
        g["window"] = Value::Null;
        g["needed"] = Value::Null;
        verify(&p, &g, "pin").unwrap();
        g["needed"] = json!(0);
        assert!(verify(&p, &g, "pin").is_err());
    }

    #[test]
    fn invalid_inventory_and_evidence() {
        let (p, g) = sample();
        for (key, value) in [
            ("/completion/strict_drop_bp_exclusive", json!(301)),
            ("/targets/2", json!("a")),
            ("/current/0", json!("b")),
            ("/sequence/1", json!("a")),
            ("/backlog/2/id", json!("c")),
            ("/spec", json!({})),
            ("/workflows/0/6", json!(["f", "f"])),
            ("/workflows/0", json!([])),
        ] {
            let mut bad = p.clone();
            *bad.pointer_mut(key).unwrap() = value;
            assert!(verify(&bad, &g, "pin").is_err(), "{key}");
        }
        for (key, value) in [
            ("/ready", json!(1)),
            ("/qualified", json!(false)),
            ("/readiness", json!(9)),
            ("/progress", json!(31)),
            ("/progress", json!(110)),
            ("/targets", json!(4)),
            ("/states/planned", json!(u64::MAX)),
            ("/thresholds/2", json!(2)),
            ("/window/ranks", json!([1, 2])),
            ("/window/done", json!(1)),
            ("/window/in_progress", json!(1)),
            ("/window/planned", json!(0)),
            ("/needed", json!(0)),
            ("/outside", json!(u64::MAX)),
            ("/done", json!(3)),
            ("/verified", json!(["a", "c", "c"])),
            (
                "/effects",
                json!({"a":{"lower":["calls"]},"b":{"lower":["calls"]}}),
            ),
            ("/effects/c/lower", json!([])),
            ("/effects/c/lower", json!(["calls", "calls"])),
            ("/rejected", json!({"b":"dependency"})),
            ("/run_stages", json!([10, 30])),
            ("/stages/0/ok", json!(false)),
            ("/stages/7/id", json!(10)),
            ("/stages/7/ok", json!(false)),
            ("/domains_due", json!([10, 10])),
            ("/domains_due", json!([10, 81])),
            ("/domains_due", json!([0])),
            ("/domains_due", json!([110])),
        ] {
            let mut bad = g.clone();
            *bad.pointer_mut(key).unwrap() = value;
            assert!(verify(&p, &bad, "pin").is_err(), "{key}");
        }
    }
}
