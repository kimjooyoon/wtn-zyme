use super::{History, R, Value, catalog, hash, json};
use std::{collections::BTreeMap, sync::OnceLock};

type Row = &'static Value;

fn names() -> &'static BTreeMap<&'static str, Row> {
    static NAMES: OnceLock<BTreeMap<&'static str, Row>> = OnceLock::new();
    NAMES.get_or_init(|| {
        catalog()["catalog"]
            .as_array()
            .unwrap()
            .iter()
            .map(|r| (r[0].as_str().unwrap(), r))
            .collect()
    })
}

fn plans() -> &'static BTreeMap<String, Vec<Row>> {
    static PLANS: OnceLock<BTreeMap<String, Vec<Row>>> = OnceLock::new();
    PLANS.get_or_init(|| {
        let mut plans: BTreeMap<String, Vec<Row>> = BTreeMap::new();
        for row in catalog()["catalog"].as_array().unwrap() {
            plans.entry(hash(&row[2])).or_default().push(row);
        }
        plans
    })
}

fn shapes() -> &'static BTreeMap<Vec<u8>, Vec<Row>> {
    static SHAPES: OnceLock<BTreeMap<Vec<u8>, Vec<Row>>> = OnceLock::new();
    SHAPES.get_or_init(|| {
        let mut shapes: BTreeMap<Vec<u8>, Vec<Row>> = BTreeMap::new();
        for &row in names().values() {
            if let Some(key) = shape(&row[2]) {
                shapes.entry(key).or_default().push(row);
            }
        }
        shapes
    })
}

fn terms(s: &str) -> impl Iterator<Item = &str> {
    s.split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|s| !s.is_empty())
}

fn words() -> &'static BTreeMap<String, Vec<Row>> {
    static TABLE: OnceLock<BTreeMap<String, Vec<Row>>> = OnceLock::new();
    TABLE.get_or_init(|| {
        let mut words: BTreeMap<String, Vec<Row>> = BTreeMap::new();
        for (&name, &row) in names() {
            let ports = row[1]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str);
            let ops = row[2][2]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|op| op[0].as_str());
            for word in std::iter::once(name)
                .chain(ports)
                .chain(ops)
                .flat_map(terms)
            {
                let list = words.entry(word.to_ascii_lowercase()).or_default();
                if list.last().is_none_or(|r| r[0] != row[0]) {
                    list.push(row);
                }
            }
        }
        words
    })
}

pub(super) fn named(name: &str) -> Option<Row> {
    names().get(name).copied()
}

pub(super) fn same(spec: &Value) -> Option<Row> {
    plans()
        .get(&hash(spec))?
        .iter()
        .copied()
        .find(|row| &row[2] == spec)
}

pub(super) fn hit(row: Row, kind: &str) -> Value {
    json!([kind, row[0], ["needs", row[0]]])
}

fn shape(spec: &Value) -> Option<Vec<u8>> {
    let [v, arity, nodes, roots] = spec.as_array()?.as_slice() else {
        return None;
    };
    let body = nodes.as_array()?;
    if !v.is_u64()
        || arity.as_u64()? > 16
        || roots.as_array()?.is_empty()
        || body.is_empty()
        || body.len() > 64
    {
        return None;
    }
    let ops = body
        .iter()
        .map(|op| {
            let (key, args) = op.as_array()?.split_first()?;
            (key.is_string() || key.is_u64()).then_some((key, args.len()))
        })
        .collect::<Option<Vec<_>>>()?;
    serde_json::to_vec(&(v, arity, ops)).ok()
}

pub(super) fn candidates(query: &Value) -> R<Vec<Value>> {
    matches(query, usize::MAX)
}

fn matches(query: &Value, limit: usize) -> R<Vec<Value>> {
    if let Some(s) = query.as_str() {
        if s.len() > 96
            || !s.is_ascii()
            || s.contains('#')
            || s.bytes().any(|c| c.is_ascii_control())
        {
            return Err((27, 1));
        }
        let s = s.to_ascii_lowercase();
        if let Some(row) = named(&s) {
            return Ok(vec![hit(row, "exact_name")]);
        }
        let mut sets = Vec::new();
        for word in terms(&s) {
            if sets.len() == 8 {
                return Err((27, 1));
            }
            sets.push(words().get(word).map_or(&[][..], Vec::as_slice));
        }
        sets.sort_by_key(|rs| rs.len());
        let (first, rest) = sets.split_first().ok_or((27, 1))?;
        let hits: Vec<_> = first
            .iter()
            .filter(|row| {
                rest.iter().all(|set| {
                    set.binary_search_by_key(&row[0].as_str(), |other| other[0].as_str())
                        .is_ok()
                })
            })
            .take(limit)
            .map(|row| hit(row, "terms"))
            .collect();
        return Ok(if hits.is_empty() {
            vec![json!(["unknown",{"call":"find","args":[0,s]}])]
        } else {
            hits
        });
    }
    if serde_json::to_vec(query).map_err(|_| (27, 1))?.len() > 16384 {
        return Err((4, 1));
    }
    if let Some(row) = same(query) {
        return Ok(vec![hit(row, "exact_plan")]);
    }
    let mut hits = similar(query).ok_or((27, 1))?;
    if hits.is_empty() {
        hits.push(json!(["unknown", "plan"]));
    }
    Ok(hits)
}

pub(in crate::agent::context) fn tool_links(
    id: u16,
    query: &Value,
    implicit: bool,
) -> R<Vec<Value>> {
    let hits = if implicit {
        let Some(term) = query.as_str() else {
            return Ok(vec![]);
        };
        if let Some(row) = named(&term.to_ascii_lowercase()) {
            vec![hit(row, "exact_name")]
        } else if (2..=8).contains(&terms(term).take(9).count()) {
            matches(query, 2)?
        } else {
            return Ok(vec![]);
        }
    } else {
        candidates(query)?
    };
    if implicit && hits.len() != 1 {
        return Ok(vec![]);
    }
    Ok(hits
        .into_iter()
        .filter(|h| h[0] != "unknown")
        .map(|h| json!([id,h[0],h[1],{"call":"task","args":h[2]}]))
        .collect())
}

pub(super) fn similar(query: &Value) -> Option<Vec<Value>> {
    Some(
        shapes()
            .get(&shape(query)?)
            .into_iter()
            .flatten()
            .map(|row| hit(row, "similar_shape"))
            .collect(),
    )
}

impl History {
    pub(in crate::agent::context) fn start(&self) -> Vec<Value> {
        let mut rows = vec![json!("find")];
        for call in self.calls.iter().rev() {
            if !rows.iter().any(|n| n == &call.name) {
                rows.push(json!(call.name));
                if rows.len() == 5 {
                    break;
                }
            }
        }
        rows
    }

    pub(super) fn task_start(&self) -> Vec<Value> {
        let mut rows = Vec::new();
        for call in self.calls.iter().rev().filter(|c| c.name == "task") {
            let Some(key) = call
                .edges
                .iter()
                .find(|e| e[0] == "plan")
                .and_then(|e| e[1].as_str())
            else {
                continue;
            };
            if let Some([row]) = plans().get(key).map(Vec::as_slice)
                && !rows.iter().any(|v: &Value| v[1] == row[0])
            {
                rows.push(hit(row, "recent"));
                if rows.len() == 4 {
                    break;
                }
            }
        }
        if rows.is_empty() {
            rows.push(json!(["match", "name|terms|plan"]));
        }
        rows
    }
}
