use super::*;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Default)]
pub(super) struct Volumes {
    keys: BTreeSet<String>,
    points: BTreeMap<String, [usize; 3]>,
}

impl Volumes {
    pub(super) fn add(&mut self, jobs: &[Value], queries: &[Value], answers: &[Value]) -> R<()> {
        if jobs.is_empty() || jobs.len() != queries.len() || jobs.len() != answers.len() {
            return Err("volume cardinality");
        }
        let mut keys = BTreeSet::new();
        let mut points = self.points.clone();
        for ((j, q), a) in jobs.iter().zip(queries).zip(answers) {
            let key = j["key"].as_str().ok_or("volume key")?;
            let op = j["op"].as_str().ok_or("volume op")?;
            if key.is_empty() || self.keys.contains(key) || !keys.insert(key) {
                return Err("volume key");
            }
            let Some([code, task]) = q.as_array().map(Vec::as_slice) else {
                return Err("volume query");
            };
            let Some([run, name, args]) = task["args"].as_array().map(Vec::as_slice) else {
                return Err("volume args");
            };
            if code != 52
                || task.as_object().is_none_or(|o| o.len() != 4)
                || task["call"] != "task"
                || task["tokens"] != 4096
                || task["remaining"] != 8192
                || run != "run"
                || op.is_empty()
                || name != op
                || !args.is_array()
                || args != &j["args"]
            {
                return Err("volume identity");
            }
            let row = points.entry(op.to_owned()).or_default();
            for (sum, size) in row.iter_mut().zip([0, width(q), width(a)]) {
                *sum = sum
                    .checked_add(size)
                    .and_then(|n| n.checked_add(1))
                    .ok_or("volume overflow")?;
            }
        }
        self.keys.extend(keys.into_iter().map(str::to_owned));
        self.points = points;
        Ok(())
    }

    pub(super) fn finish(self, verified: &Value) -> R<Value> {
        let ops = verified["ops"].as_object().ok_or("volume ops")?;
        if ops.is_empty()
            || ops.len() != self.points.len()
            || self
                .points
                .iter()
                .any(|(k, row)| ops.get(k).and_then(Value::as_u64) != Some(row[0] as u64))
            || verified
                .get("zyme_calls")
                .is_some_and(|n| n != self.keys.len())
        {
            return Err("volume coverage");
        }
        Ok(json!(self.points))
    }
}

#[test]
fn rejects_crossed_queries_and_duplicate_keys_without_partial_counts() {
    let jobs = [
        job("a", "bind", json!([]), Value::Null),
        job("b", "mode", json!([]), Value::Null),
    ];
    let mut qs = verify::queries(&jobs);
    let replies = [json!([52,{"fault":"shape"}]), json!([52,{"fault":"shape"}])];
    let mut v = Volumes::default();
    qs[1][1]["args"][1] = json!("body_bind");
    assert!(v.add(&jobs, &qs, &replies).is_err());
    qs[1][1]["args"] = json!(["run", "body_mode", [0]]);
    assert!(v.add(&jobs, &qs, &replies).is_err());
    let queries = verify::queries(&jobs);
    assert!(v.add(&jobs, &queries, &replies[..1]).is_err());
    v.add(&jobs, &queries, &replies).unwrap();
    assert!(v.add(&jobs, &queries, &replies).is_err());
    let next = [job("c", "bind", json!([]), Value::Null)];
    v.add(&next, &queries[..1], &replies[..1]).unwrap();
    let result = v
        .finish(&json!({"ops":{"body_mode":1,"body_bind":2},"zyme_calls":3}))
        .unwrap();
    let request =
        r#"[52,{"args":["run","body_bind",[]],"call":"task","remaining":8192,"tokens":4096}]"#;
    assert_eq!(result["body_bind"], json!([2, (request.len() + 1) * 2, 46]));
    assert_eq!(result["body_mode"], json!([1, request.len() + 1, 23]));
}

#[test]
fn requires_exact_verified_counts() {
    let jobs = [job("a", "review", json!([]), Value::Null)];
    let qs = verify::queries(&jobs);
    for ops in [
        json!({}),
        json!({"body_review":2}),
        json!({"body_mode":1}),
        json!({"body_review":1,"body_bind":1}),
    ] {
        let mut v = Volumes::default();
        v.add(&jobs, &qs, &[json!([52,{"fault":"shape"}])]).unwrap();
        assert!(v.finish(&json!({"ops":ops})).is_err());
    }
}
