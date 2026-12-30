use super::{catalog, intent::intents};
use crate::{BTreeMap, BTreeSet, Result, Value, json};

pub fn contract() -> Value {
    json!({
        "states":["planned","in_progress","done"],
        "planned":"missing_exact_implementation_id",
        "in_progress":"implementation_without_accepted_comparison",
        "done":"implementation+test+dependencies+bound_comparison+benefit",
        "basis":"distinct_target_ids",
        "trigger":"ceil(targets*k/10)",
        "domains":"source_always_and_each_fully_covered_domain",
        "sequence":"verified_prefix_by_checkpoint_no_substitution",
        "window":"verified_prefix_only",
        "batch":{"remaining_percent_ge":30,"minimum_remaining_percent":20,"round":"ceil","extend":"family","tail":"active_checkpoint","exclude":"verified"},
        "receipt":["id","test","subject","measurement","pairs","error_bp","before","after"],
        "subject":"sha256_same_task_oracle_host_scope",
        "measurement":["key","observed","unit"],
        "before_after":super::benefit::FIELDS,
        "strict_drop_bp_exclusive":super::benefit::FLOOR,
        "discrete":["fewer_calls","eliminate_errors","fewer_pages"],
        "page_bytes":super::benefit::PAGE,
        "benefit":"strict_gain_in_declared_outcome_axis_without_other_loss",
        "bounds":{"pairs_min":super::MIN_PAIRS,"error_bp_max":super::MAX_SPREAD_BP,"decision_errors_after":0},
        "authority":"verified_ci_artifact_only",
        "examples":"never_progress"
    })
}

fn cut(total: usize, k: usize) -> usize {
    (total * k).div_ceil(10)
}

pub(super) fn ranks(step: usize) -> Option<std::ops::Range<usize>> {
    if !(10..=100).contains(&step) || !step.is_multiple_of(10) {
        return None;
    }
    let n = catalog().order.len();
    let k = step / 10;
    Some(cut(n, k - 1)..cut(n, k))
}

fn frontier(total: usize, done: usize) -> Value {
    let thresholds: Vec<_> = (1..=10).map(|i| cut(total, i)).collect();
    let pass = thresholds.iter().take_while(|&&n| n <= done).count();
    json!({"targets":total,"done":done,"thresholds":thresholds,"progress":pass*10,
        "next":(pass<10).then_some((pass+1)*10),
        "needed":thresholds.get(pass).map(|&n|n-done),
        "run_stages":(1..=pass).map(|i|10*i).collect::<Vec<_>>()})
}

pub(super) fn active(verified: impl Fn(&str) -> bool) -> Option<(usize, std::ops::Range<usize>)> {
    let order = &catalog().order;
    let i = order.iter().position(|id| !verified(id))?;
    let step = super::workflow::tranche(i, order.len());
    Some((step, ranks(step)?))
}

pub(super) fn progress(verified: impl Fn(&str) -> bool, present: impl Fn(&str) -> bool) -> Value {
    let ids = &catalog().order;
    let total = ids.len();
    let Some((_, range)) = active(&verified) else {
        let mut report = frontier(total, total);
        report["window"] = Value::Null;
        report["outside"] = json!(0);
        return report;
    };
    let batch = &ids[range.clone()];
    let passed = batch.iter().filter(|id| verified(id)).count();
    let started = batch
        .iter()
        .filter(|id| present(id) || verified(id))
        .count();
    let outside = ids[range.end..].iter().filter(|id| verified(id)).count();
    let mut report = frontier(total, range.start + passed);
    report["done"] = json!(range.start + passed + outside);
    report["outside"] = json!(outside);
    report["window"] = json!({"ranks":[range.start+1,range.end],"planned":batch.len()-started,
        "in_progress":started-passed,"done":passed});
    report
}

pub(super) fn cost(v: &Value) -> Result<[u64; 5]> {
    let c: [u64; 5] = serde_json::from_value(v.clone())?;
    if c[2] == 0 || c[3] == 0 {
        return Err("zero_cost".into());
    }
    Ok(c)
}

pub(crate) fn comparison(row: &Value, check: super::Check) -> Result<Option<&'static str>> {
    let (metric, op, threshold, unit) = check;
    let measure = &row[3];
    if !row.as_array().is_some_and(|v| v.len() == 8)
        || !row[2]
            .as_str()
            .is_some_and(|x| x.len() == 64 && x.bytes().all(|b| b.is_ascii_hexdigit()))
        || !measure.as_array().is_some_and(|v| v.len() == 3)
        || measure[0] != metric
        || measure[2] != unit
    {
        return Err("contract".into());
    }
    let n = measure[1].as_u64().ok_or("observed")?;
    let a = cost(&row[6])?;
    let b = cost(&row[7])?;
    Ok(
        if row[4].as_u64().ok_or("pairs")? < super::MIN_PAIRS as u64
            || row[5].as_u64().ok_or("error")? > super::MAX_SPREAD_BP
        {
            Some("inconclusive")
        } else if !(match op {
            "eq" => n == threshold,
            "le" => n <= threshold,
            "ge" => n >= threshold,
            _ => false,
        }) {
            Some("threshold")
        } else {
            super::benefit::reject(row[0].as_str().ok_or("target")?, &a, &b)
        },
    )
}

fn members(id: &str) -> impl Iterator<Item = &'static str> + '_ {
    catalog()
        .items
        .iter()
        .filter(move |(_, l)| l.family == id)
        .map(|(k, _)| k.as_str())
}

pub fn family_done(id: &str, verified: impl FnMut(&str) -> bool) -> bool {
    let mut matching = members(id).peekable();
    matching.peek().is_some() && matching.all(verified)
}

pub(super) enum Need {
    Live(&'static str),
    Done(&'static str),
}

pub(super) fn prerequisites(id: &str, live: impl Fn(&str) -> bool, mut emit: impl FnMut(Need)) {
    let c = catalog();
    let l = &c.items[id];
    if let Some(a) = &l.after {
        emit(Need::Done(a));
    }
    for d in c.specs[l.family]["needs"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(Value::as_str)
    {
        if !live(d) {
            let mut matching = members(d).peekable();
            if matching.peek().is_none() {
                emit(Need::Live(d));
            }
            for k in matching {
                emit(Need::Done(k));
            }
        }
    }
    for r in intents()[l.family].reference {
        if !live(r) {
            emit(Need::Live(r));
        }
    }
}

pub fn assess(p: &Value, graph: &Value, rows: Option<&Value>) -> Result<Value> {
    checked(p, graph, rows, &BTreeSet::new())
}

pub(super) fn checked(
    p: &Value,
    graph: &Value,
    rows: Option<&Value>,
    blocked: &BTreeSet<&str>,
) -> Result<Value> {
    let c = catalog();
    let live: BTreeSet<&str> = p["current"]
        .as_array()
        .ok_or("current")?
        .iter()
        .filter_map(Value::as_str)
        .collect();
    let mut candidates = BTreeMap::new();
    let mut rejected = BTreeMap::new();
    let mut done = BTreeSet::new();
    let mut seen = BTreeSet::new();
    if let Some(v) = rows {
        let files = graph["files"].as_object().ok_or("files")?;
        let edges = graph["edges"].as_array().ok_or("edges")?;
        let mut checks = BTreeSet::new();
        for e in edges {
            if matches!(e[1].as_str(), Some("test" | "checked_by")) {
                checks.insert((e[0].as_str().ok_or("node")?, e[2].as_str().ok_or("edge")?));
            }
        }
        for row in v.as_array().ok_or("rows")? {
            let id = row[0].as_str().ok_or("id")?;
            let leaf = c.items.get(id).ok_or("target")?;
            let file = row[1].as_str().ok_or("test")?;
            if !live.contains(id)
                || !seen.insert(id)
                || !checks.contains(&(id, file))
                || !files.contains_key(file)
            {
                return Err("unbound".into());
            }
            if let Some(why) = comparison(row, leaf.check)? {
                rejected.insert(id, why);
            } else if blocked.contains(id) {
                rejected.insert(id, "head_control");
            } else {
                candidates.insert(id, row);
            }
        }
    }
    for id in &c.order {
        if !candidates.contains_key(id.as_str()) {
            continue;
        }
        let mut missing = false;
        prerequisites(
            id,
            |k| live.contains(k),
            |need| {
                missing |= match need {
                    Need::Done(k) => !done.contains(k),
                    Need::Live(_) => true,
                };
            },
        );
        if missing {
            rejected.insert(id.as_str(), "dependency");
        } else {
            done.insert(id.as_str());
        }
    }
    let total = c.items.len();
    let active = c
        .items
        .keys()
        .filter(|id| live.contains(id.as_str()))
        .count();
    let mut result = progress(|id| done.contains(id), |id| live.contains(id));
    if p["completion"].get("batch").is_some() {
        if p["completion"]["batch"] != contract()["batch"] || p["sequence"] != json!(c.order) {
            return Err("batch_contract".into());
        }
        result["batch"] =
            super::batch::select(|id| done.contains(id), |id| live.contains(id)).summary;
    }
    result["states"] =
        json!({"planned":total-active,"in_progress":active-done.len(),"done":done.len()});
    let mut changes = BTreeMap::new();
    for &id in &done {
        let row = candidates[id];
        let a = cost(&row[6])?;
        let b = cost(&row[7])?;
        let gain = super::benefit::expected(id).gained(&a, &b);
        changes.insert(
            id,
            json!({"subject":row[2],"test":row[1],"check":row[3],"pairs":row[4],
            "error_bp":row[5],"before":a,"after":b,"lower":gain}),
        );
    }
    let mut domains = Vec::new();
    for stage in &super::STAGES {
        if stage.id == 10
            || c.items
                .iter()
                .filter(|(_, leaf)| leaf.stage == stage.id)
                .all(|(id, _)| done.contains(id.as_str()))
        {
            domains.push(stage.id);
        }
    }
    result["domains_due"] = json!(domains);
    result["effects"] = json!(changes);
    result["verified"] = json!(done);
    result["rejected"] = json!(rejected);
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn deciles_use_integer_ceiling_and_no_partial_credit() {
        for n in [540usize, 541, 542, 1001] {
            for k in 1..=10 {
                let cut = (n * k).div_ceil(10);
                assert_eq!(frontier(n, cut - 1)["progress"], (k - 1) * 10);
                assert_eq!(frontier(n, cut)["progress"], k * 10);
                assert_eq!(frontier(n, cut - 1)["needed"], 1);
            }
        }
    }

    #[test]
    fn no_promotion_by_presence_alone() {
        let id = "wtn-zyme#feature_index.symbol_origin";
        let test = "wtn-zyme/tests/pair.rs";
        let p = json!({"current":[id,"wtn-zyme#source_graph","formal#find","wtn-zyme#find"]});
        let g = json!({"files":{(test):[]},"edges":[[id,"test",test]]});
        let base = json!([
            id,
            test,
            "a".repeat(64),
            ["dangling_features", 0, "ids"],
            31,
            300,
            [4, 256, 100, 100, 0],
            [1, 128, 100, 100, 0]
        ]);
        let run = |r: &Value| assess(&p, &g, Some(&json!([r]))).unwrap();
        assert_eq!(assess(&p, &g, None).unwrap()["states"]["in_progress"], 1);
        assert_eq!(run(&base)["verified"], json!([id]));
        for (j, value, why) in [
            (4, json!(30), "inconclusive"),
            (5, json!(301), "inconclusive"),
            (3, json!(["dangling_features", 1, "ids"]), "threshold"),
            (7, base[6].clone(), "no_benefit"),
            (7, json!([1, 128, 99, 101, 0]), "regression"),
            (7, json!([1, 3, 1, 1, 1]), "regression"),
        ] {
            let mut bad = base.clone();
            bad[j] = value;
            assert_eq!(run(&bad)["rejected"][id], why);
            assert_eq!(run(&bad)["done"], 0);
        }
        assert!(assess(&p, &g, Some(&json!([base, base]))).is_err());
        assert!(assess(&p, &json!({"files":{},"edges":[]}), Some(&json!([base]))).is_err());
        assert_eq!(
            assess(&json!({"current":[id]}), &g, Some(&json!([base]))).unwrap()["rejected"][id],
            "dependency"
        );
    }
}
