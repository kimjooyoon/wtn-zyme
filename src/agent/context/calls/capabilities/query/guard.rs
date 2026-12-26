use super::*;

impl Graph {
    pub(super) fn guard(&self, agent: Scope, mut clauses: &[Value]) -> R<Vec<Value>> {
        let flat = clauses.first().is_some_and(Value::is_string);
        if !(1..=48).contains(&clauses.len()) || (flat && !clauses.iter().all(Value::is_string)) {
            return Err((27, 0));
        }
        let exact = |v: &Value| match v {
            Value::String(s) => self.names.get(s.as_str()).copied(),
            _ => v
                .as_u64()
                .and_then(|n| Id::try_from(n).ok())
                .filter(|i| self.nodes.contains_key(i)),
        };
        let mut failure = None;
        let mut count = 0;
        while !clauses.is_empty() {
            let i = count;
            if i == 16 {
                return Err((27, i));
            }
            count += 1;
            let parts = if flat {
                let pred = clauses.get(1).and_then(Value::as_str).ok_or((27, i))?;
                let width = if state_key(pred) { 2 } else { 3 };
                clauses.split_off(..width).ok_or((27, i))?
            } else {
                clauses
                    .split_off_first()
                    .and_then(Value::as_array)
                    .ok_or((27, i))?
                    .as_slice()
            };
            if !matches!(parts.len(), 2 | 3)
                || parts
                    .iter()
                    .any(|v| !v.is_u64() && v.as_str().is_none_or(|s| s.is_empty() || s.len() > 96))
            {
                return Err((27, i));
            }
            let pred = parts[1].as_str().ok_or((27, i))?;
            if parts.len() == 2 && !state_key(pred)
                || parts.len() == 3 && !Relation::ALL.iter().any(|r| r.key() == pred)
            {
                return Err((27, i));
            }
            if failure.is_some() {
                continue;
            }
            let Some(id) = exact(&parts[0]) else {
                failure = Some(vec![json!([0, i, "unknown", 0])]);
                continue;
            };
            let n = &self.nodes[&id];
            let pass = if let Some(target) = parts.get(2) {
                let Some(to) = exact(target) else {
                    failure = Some(vec![json!([0, i, "unknown", 2])]);
                    continue;
                };
                n.out.iter().any(|&(rel, t)| rel.key() == pred && t == to)
            } else {
                n.state(agent) == pred
            };
            if !pass {
                failure = Some(vec![
                    json!([0, i, "mismatch"]),
                    self.row(agent, id),
                    json!({"call":"find","args":[3,id]}),
                ]);
            }
        }
        Ok(failure.unwrap_or_else(|| vec![json!([1, count])]))
    }
}
