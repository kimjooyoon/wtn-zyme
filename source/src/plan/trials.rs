use super::{assess, benefit, pairs, status};
use crate::{BTreeSet, Graph, Result, Value, json, native::duel};

pub(crate) struct Trial {
    pub batch: Value,
    pub detail: Value,
    pub blocked: Vec<Value>,
}

pub(crate) fn assessed(
    p: &Value,
    graph: &Value,
    manual: Option<&Value>,
    trials: Vec<Trial>,
    ledger: Option<&Value>,
) -> Result<Value> {
    let mut rows = match manual {
        Some(m) => m.as_array().ok_or("trial_manual")?.clone(),
        None => Vec::new(),
    };
    let discovery = graph["files"].get(duel::columns::lookup::FILE).is_some();
    let restart = graph["files"].get(duel::columns::restart::FILE).is_some();
    let mut ids = vec![duel::REVIEW_ID, duel::GATHER_ID];
    if graph["files"].get(duel::FLIGHT_FILE).is_some() {
        ids.extend(duel::FLIGHT_IDS);
    }
    if graph["files"].get(duel::CLOSE_FILE).is_some() {
        ids.extend(duel::CLOSE_IDS);
    }
    if graph["files"].get(duel::EPOCH_FILE).is_some() {
        ids.extend(duel::epoch_ids());
    }
    if graph["files"].get(duel::columns::FILE).is_some() {
        ids.extend(duel::columns::ids(
            graph["files"].get(duel::columns::ACCESS_FILE).is_some(),
            graph["files"].get(duel::columns::bindings::FILE).is_some(),
            restart,
            discovery,
        ));
    }
    if graph["files"].get(duel::TRIAL_FILE).is_some() {
        if rows
            .iter()
            .any(|r| r[0].as_str().is_some_and(|s| ids.contains(&s)))
        {
            return Err("trial_reserved".into());
        }
    } else if !trials.is_empty() {
        return Err("trial_version".into());
    }
    if trials.is_empty() {
        return assess(p, graph, manual);
    }
    if graph["files"].get(duel::columns::schedule::FILE).is_some() {
        let ledger = ledger.and_then(Value::as_array).ok_or("trial_schedule")?;
        let scheduled = ledger.iter().filter(|r| super::screen::scheduled(r));
        let mut expected = duel::columns::ids(true, true, restart, discovery);
        let mut skipped = BTreeSet::new();
        for r in scheduled {
            let id = expected.next().ok_or("trial_schedule_extra")?;
            let source = duel::columns::restart::source(id, true);
            if r[1] != id || r[6] != duel::columns::restart::SOURCES[source] {
                return Err("trial_schedule_order".into());
            }
            let (a, b) = super::screen::prepared(r).ok_or("trial_schedule_cost")?;
            if r[8][5] != id
                || r[8][1] != json!(super::screen::reject(id, a, b))
                || r[3].is_null() != super::screen::skipped(r)
            {
                return Err("trial_schedule_hold".into());
            }
            if super::screen::skipped(r) {
                skipped.insert(id);
            }
        }
        if expected.next().is_some() {
            return Err("trial_schedule_missing".into());
        }
        ids.retain(|id| !skipped.contains(id));
    }
    if !trials
        .iter()
        .map(|t| t.batch[0].as_str())
        .eq(ids.iter().copied().map(Some))
    {
        return Err("trial_set".into());
    }
    let held: BTreeSet<_> = ids
        .iter()
        .copied()
        .zip(&trials)
        .filter_map(|(id, t)| (!t.blocked.is_empty()).then_some(id))
        .collect();
    let start = rows.len();
    let batches = trials.iter().map(|t| t.batch.clone()).collect::<Vec<_>>();
    rows.extend(
        pairs::reduce(&Value::Array(batches))?
            .as_array()
            .ok_or("trial_data")?
            .iter()
            .cloned(),
    );
    let rows = Value::Array(rows);
    let admission = status::checked(p, graph, Some(&rows), &held)?;
    let mut claimed = rows.as_array().ok_or("trial_data")?[..start].to_vec();
    for (i, id) in ids.iter().enumerate() {
        if admission["effects"].get(id).is_some() {
            claimed.push(rows[start + i].clone());
        }
    }
    let mut outcome = assess(p, graph, Some(&Value::Array(claimed)))?;
    for (i, (id, t)) in ids.into_iter().zip(trials).enumerate() {
        let row = &rows[start + i];
        let why = &admission["rejected"][id];
        if why.is_null() != outcome["effects"].get(id).is_some() {
            return Err("trial_admission".into());
        }
        let a = status::cost(&row[6])?;
        let b = status::cost(&row[7])?;
        let higher: Vec<_> = benefit::FIELDS
            .iter()
            .enumerate()
            .filter_map(|(k, s)| (b[k] > a[k]).then_some(s))
            .collect();
        outcome["trials"][id] = json!({"hold":why,"test":row[1],"subject":row[2],
            "measure":row[3],"pairs":row[4],"error_bp":row[5],"before":a,"after":b,
            "higher":higher,"lower":benefit::expected(id).gained(&a,&b),"controls":t.blocked,
            "profile":t.detail});
    }
    Ok(outcome)
}

pub(crate) fn bind_trials(g: &mut Graph, gate: &Value, node: &str) -> Result<()> {
    let Some(trials) = gate.get("trials") else {
        return Ok(());
    };
    super::admission::bind(g, node);
    for (id, v) in trials.as_object().ok_or("trial_map")? {
        let subject = format!("trial/{}", v["subject"].as_str().ok_or("trial_subject")?);
        g.data.nodes.insert(subject.clone());
        g.data.link(id, "trial", &subject);
        g.data.link(&subject, "observed_on", node);
        g.data.link(
            &subject,
            "checked_by",
            v["test"].as_str().ok_or("trial_test")?,
        );
        for file in [
            if id == duel::REVIEW_ID {
                duel::TRIAL_FILE
            } else if duel::FLIGHT_IDS.contains(&id.as_str()) {
                duel::FLIGHT_FILE
            } else if duel::CLOSE_IDS.contains(&id.as_str()) {
                duel::CLOSE_FILE
            } else if duel::epoch_ids().any(|s| s == id) {
                duel::EPOCH_FILE
            } else if duel::columns::ids(true, true, true, true).any(|s| s == id) {
                duel::columns::FILE
            } else {
                duel::GATHER_FILE
            },
            "wtn-zyme/source/src/native/duel/trials.rs",
            "wtn-zyme/source/src/plan/trials.rs",
        ] {
            if g.data.files.contains(file) {
                g.data.link(&subject, "measured_by", file);
            }
        }
        if v["profile"]["scope"][8][0] == "lookup" {
            g.data
                .link(&subject, "measured_by", duel::columns::lookup::FILE);
        }
        if v["profile"]["scope"][8][0] == "restart" {
            g.data
                .link(&subject, "measured_by", duel::columns::restart::FILE);
        }
        if v["profile"]["scope"][8][0] == "payout_positions" {
            g.data.link(&subject, "uses", "wtn-zyme#payout_positions");
            g.data
                .link(&subject, "measured_by", duel::columns::bindings::FILE);
        }
        if v["profile"]["scope"][0] == 110 {
            g.data.link(&subject, "uses", "wtn-zyme#indexed_plan");
            g.data
                .link(&subject, "checked_by", duel::columns::schedule::FILE);
        }
        g.trials.insert(id.clone(), v.clone());
    }
    Ok(())
}

impl Graph {
    pub(super) fn spread(&self, args: &[Value]) -> Option<Vec<Value>> {
        let [id] = args else { return None };
        let trial = self.trials.get(id.as_str()?)?;
        let Some(range) = trial["profile"].get("spread") else {
            return Some(vec![json!(["hold", "missing_series", id])]);
        };
        let mut out = vec![
            json!(["trial", trial["subject"], "limit_bp", range[0]]),
            json!([
                "fields",
                "arm",
                "metric",
                "spread_bp",
                "min[index0,value]",
                "max[index0,value]"
            ]),
        ];
        out.extend(range[2].as_array()?.iter().cloned());
        out.push(json!(["plan-observations.json", range[1]]));
        if let Some(next) = self
            .paired
            .next("columns", id.as_str()?)
            .or_else(|| self.paired.next("trial", id.as_str()?))
        {
            out.push(next);
        }
        Some(out)
    }

    pub(super) fn trial_index(&self) -> Vec<Value> {
        if self.trials.is_empty() {
            return vec![json!([
                "hold",
                "unmeasured",
                "trials",
                self.repos.get("wtn-zyme")
            ])];
        }
        self.trials
            .iter()
            .map(|(id, v)| json!([id, v["hold"], v["pairs"], v["error_bp"], ["worth", id]]))
            .collect()
    }
}

pub(super) fn detail(v: &Value) -> Vec<Value> {
    let p = &v["profile"];
    let mut rows = vec![
        json!([
            "trial",
            v["subject"],
            v["hold"],
            v["pairs"],
            "spread_bp",
            v["error_bp"]
        ]),
        json!(["task", p["scope"], v["measure"]]),
        json!(["min_before_max_after", v["before"], v["after"]]),
        json!(["p50_ns_p95_ns_max_B", p["p50_ns_p95_ns_max_B"]]),
        json!(["floor_milli", p["ratio_floor_milli"], "1000x", p["1000x"]]),
        json!(["higher", v["higher"], "lower", v["lower"]]),
    ];
    if let Some(controls) = v["controls"].as_array() {
        for control in controls {
            rows.push(json!(["head", control]));
        }
    }
    rows
}

#[cfg(test)]
mod tests;
