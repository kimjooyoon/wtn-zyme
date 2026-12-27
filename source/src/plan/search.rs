use super::{STAGES, backlog, catalog, intent::intents};
use crate::{BTreeMap, BTreeSet, Graph, Value, json};

impl Graph {
    pub(super) fn active(&self) -> Option<(usize, std::ops::Range<usize>)> {
        super::status::active(|id| self.inventory.verified.contains(id))
    }

    pub(super) fn blocked(&self, id: &str) -> Vec<String> {
        let c = catalog();
        if let Some((step, range)) = self.active()
            && !self.inventory.verified.contains(id)
            && !c.order[range].iter().any(|x| x == id)
        {
            return vec![format!("checkpoint/{step}")];
        }
        let l = &c.items[id];
        let mut missing: Vec<_> = c.specs[l.family]["needs"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(Value::as_str)
            .filter(|key| !self.inventory.available(key))
            .map(str::to_owned)
            .collect();
        if let Some(prev) = &l.after
            && self.inventory.state(prev) != "done"
        {
            missing.push(prev.clone());
        }
        missing
    }

    fn choices(&self, key: &Value) -> Option<Vec<Value>> {
        let c = catalog();
        let mut known = BTreeSet::new();
        let goal = match key {
            Value::String(s) => s.as_str(),
            Value::Object(args) => {
                if args.keys().any(|k| !matches!(k.as_str(), "goal" | "known")) {
                    return None;
                }
                let ids = args.get("known")?.as_array()?;
                if ids.len() > 32 {
                    return None;
                }
                for v in ids {
                    let id = v.as_str()?;
                    if !self.inventory.live.contains_key(id) || !known.insert(id) {
                        return None;
                    }
                }
                args.get("goal")?.as_str()?
            }
            _ => return None,
        };
        let mut options = Vec::new();
        for (&family, task) in intents() {
            if !goal.is_empty() && goal != task.goal && goal != family {
                continue;
            }
            let mut choices = Vec::new();
            for id in &c.order {
                let leaf = &c.items[id];
                if leaf.family != family || self.inventory.state(id) == "done" {
                    continue;
                }
                let missing = self.blocked(id);
                choices.push((
                    missing.len(),
                    !self.inventory.live.contains_key(id),
                    id,
                    missing,
                ));
            }
            if let Some((n, unstarted, id, blocked)) = choices.into_iter().min() {
                let refs = task
                    .reference
                    .iter()
                    .filter(|r| !known.contains(**r))
                    .collect::<Vec<_>>();
                let unknown = refs.len();
                let verdict = if n != 0 {
                    "blocked"
                } else if unstarted {
                    "design"
                } else {
                    "verify"
                };
                options.push((
                    (n, unstarted, unknown, id),
                    json!({"goal":task.goal,"decision":task.decision,
                    "id":id,"next":verdict,"blocked":blocked,"compare_to":refs,"gain":task.gain}),
                ));
            }
        }
        options.sort_by_key(|item| item.0);
        Some(options.into_iter().map(|(_, row)| row).collect())
    }

    pub fn roadmap(&self, op: &str, key: &Value) -> Option<Vec<Value>> {
        let c = catalog();
        let inv = &self.inventory;
        let mut out = Vec::new();
        match op {
            "goals" if key == "" => {
                let mut by_goal = BTreeMap::<_, [usize; 3]>::new();
                for (id, item) in &c.items {
                    let task = &intents()[item.family];
                    let state = match inv.state(id) {
                        "planned" => 0,
                        "in_progress" => 1,
                        _ => 2,
                    };
                    by_goal.entry(task.goal).or_default()[state] += 1;
                }
                out.extend(by_goal.into_iter().map(|(goal, n)| json!([goal, n])));
            }
            "choose" => return self.choices(key),
            "roadmap" => {
                let filter = key.as_str().unwrap_or("");
                if !key.is_string() && !STAGES.iter().any(|s| key == s.id) {
                    return None;
                }
                for id in &c.order {
                    let l = &c.items[id];
                    let goal = intents()[l.family].goal;
                    let state = inv.state(id);
                    if key == l.stage
                        || (key.is_string()
                            && (id.starts_with(filter)
                                || state == filter
                                || goal == filter
                                || filter == l.input
                                || filter == l.output))
                    {
                        out.push(json!([id, state, l.stage, goal]));
                    }
                }
            }
            "feature" | "why" => {
                let id = key.as_str()?;
                let leaf = c.items.get(id)?;
                let task = &intents()[leaf.family];
                if op == "feature" {
                    out.push(json!([id, inv.state(id), leaf.family, leaf.stage]));
                    out.extend(inv.inspection(id));
                    out.push(json!(["io", leaf.input, leaf.output]));
                    out.push(json!(["probe", leaf.probe]));
                    out.push(json!(["reject", leaf.reject]));
                    out.push(json!(["check", leaf.check]));
                    if let Some(a) = &leaf.after {
                        out.push(json!(["after", a]))
                    }
                    for n in c.specs[leaf.family]["needs"].as_array()? {
                        out.push(json!(["needs", n]));
                    }
                } else {
                    out.push(json!([id, inv.state(id), task.goal, task.decision]));
                    out.push(json!(["compare_to", task.reference, task.gain]));
                    out.push(json!(["reject", leaf.reject]));
                    for n in self.blocked(id) {
                        out.push(json!(["blocked_by", n]))
                    }
                    if !inv.live.contains_key(id) {
                        out.push(json!(["absent", "implementation"]))
                    } else if !inv.verified.contains(id) {
                        out.push(json!(["absent", "accepted_evidence"]))
                    }
                    out.push(json!(["origin", "design", "no_inferred_cause"]));
                }
            }
            "metric" => {
                let metric = key.as_str()?;
                let stage = STAGES
                    .iter()
                    .find(|s| s.checks.iter().any(|x| x.0 == metric))?;
                let check = stage.checks.iter().find(|r| r.0 == metric)?;
                out.push(json!([stage.id, check]));
                out.push(json!(["method", stage.method]));
                for (id, l) in &c.items {
                    if l.check.0 == metric {
                        out.push(json!(["target", id]))
                    }
                }
                for (id, spec) in &c.specs {
                    if spec["metrics"].as_array()?.iter().any(|x| x == metric) {
                        out.push(json!(["spec", id]))
                    }
                }
            }
            "spec" | "example" => {
                let id = key.as_str()?;
                let spec = c.specs.get(id)?;
                if op == "example" {
                    out.push(json!(["synthetic", id, spec["sample"]]));
                } else {
                    let task = &intents()[id];
                    out.push(json!([id, task.goal, task.decision, task.gain]));
                    out.push(json!(["compare_to", task.reference]));
                    for field in ["needs", "input", "output", "probe", "reject", "metrics"] {
                        for v in spec[field].as_array()? {
                            out.push(json!([field, v]))
                        }
                    }
                }
            }
            "probe" => {
                let (id, sample) = if let Some(id) = key.as_str() {
                    (id, &c.specs.get(id)?["sample"])
                } else {
                    let [k, s] = key.as_array()?.as_slice() else {
                        return None;
                    };
                    (k.as_str()?, s)
                };
                if !c.specs.contains_key(id) {
                    return None;
                }
                out.push(
                    json!({"accepted":backlog::probe(id,sample),"synthetic":true,"promote":false}),
                )
            }
            "milestones" if key == "" => out.push(super::status::progress(
                |id| inv.verified.contains(id),
                |id| inv.live.contains_key(id),
            )),
            "worth" => return self.worth(key),
            "forecast" => return super::benefit::forecast(key),
            "lookup" => return self.lookup(key),
            "samples" if key == "" => {
                for (field, value) in super::pairs::schema().as_object()? {
                    out.push(json!([field, value]))
                }
            }
            "criteria" if key == "" => {
                for (field, value) in super::status::contract().as_object()? {
                    out.push(json!([field, value]));
                }
            }
            _ => return None,
        }
        Some(out)
    }
}
