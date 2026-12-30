use super::{
    benefit::{self, Measure},
    catalog, status,
};
use crate::{Graph, Value, json};

pub(crate) const FILE: &str = "wtn-zyme/source/src/plan/screen.rs";
pub(crate) type Fixed = [u64; 3];

pub(crate) fn api() -> Value {
    json!([
        "work",
        "screen|[screen,id]",
        "fixed calls bytes errors before timing, no promotion"
    ])
}

fn costs([calls, bytes, errors]: Fixed, dynamic: u64) -> [u64; 5] {
    [calls, bytes, dynamic, dynamic, errors]
}

pub(crate) fn reject(id: &str, a: Fixed, b: Fixed) -> Option<&'static str> {
    benefit::reject(id, &costs(a, 2), &costs(b, 1))
}

pub(super) fn limit(m: Measure, before: Fixed) -> Value {
    if matches!(m, Measure::Time | Measure::Peak) {
        return json!("measure");
    }
    let a = costs(before, 1);
    let k = m as usize;
    if a[k] == 0 {
        return Value::Null;
    }
    if matches!(m, Measure::Errors) {
        return json!(0);
    }
    let (mut good, mut bad) = (0, a[k]);
    let mut b = a;
    while bad - good > 1 {
        let mid = good + (bad - good) / 2;
        b[k] = mid;
        if m.improves(&a, &b) {
            good = mid;
        } else {
            bad = mid;
        }
    }
    json!(good)
}

fn explain(id: &str, a: Fixed, b: Fixed) -> Vec<Value> {
    let w = benefit::expected(id);
    let axes: Vec<_> = w
        .benefits
        .iter()
        .map(|&m| (m.field(), limit(m, a)))
        .collect();
    let higher: Vec<_> = [0, 1, 4]
        .into_iter()
        .enumerate()
        .filter_map(|(i, k)| (b[i] > a[i]).then_some(benefit::FIELDS[k]))
        .collect();
    vec![
        json!(["fixed", ["calls", "input_bytes", "decision_errors"], a, b]),
        json!(["lower_any_max_inclusive", axes, "null", "zero_baseline"]),
        json!(["higher", higher, "decision_errors_required", 0]),
        json!([
            "unknown",
            ["elapsed_ns", "peak_bytes"],
            "pairs_min",
            super::MIN_PAIRS,
            "spread_max_bp",
            super::MAX_SPREAD_BP
        ]),
    ]
}

pub(super) fn forecast(id: &str, left: &Value, right: &Value) -> Option<Vec<Value>> {
    let a = serde_json::from_value::<Fixed>(left.clone()).ok()?;
    let b = serde_json::from_value::<Fixed>(right.clone()).ok()?;
    let mut out = vec![
        json!({"outcome":benefit::expected(id).id,"hypothetical":true,"promote":false,
        "dispatch":false,"reject":reject(id,a,b),"scope":"fixed"}),
    ];
    out.extend(explain(id, a, b));
    Some(out)
}

pub(super) fn extract(v: &Value) -> Option<Fixed> {
    let [calls, bytes, _, _, errors] = status::cost(v).ok()?;
    Some([calls, bytes, errors])
}

pub(super) fn held(t: &Value, id: &str) -> Option<&'static str> {
    reject(id, extract(&t["before"])?, extract(&t["after"])?)
}

pub(super) fn prepared(c: &Value) -> Option<(Fixed, Fixed)> {
    let n = c[2][4].as_u64()?;
    Some(([n, c[2][5][0].as_u64()?, 0], [n, c[2][5][1].as_u64()?, 0]))
}

pub(crate) fn scheduled(row: &Value) -> bool {
    row[0] == "columns"
        && row[6]
            .as_str()
            .is_some_and(|s| crate::native::duel::columns::restart::SOURCES[1..].contains(&s))
}
pub(crate) fn skipped(row: &Value) -> bool {
    scheduled(row) && row[8][1].is_string()
}

pub(crate) fn columns(g: &Graph) -> std::collections::BTreeMap<&str, &Value> {
    g.ledger
        .as_ref()
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter(|r| r[0] == "columns" && r[1] != "summary")
        .filter_map(|r| Some((r[1].as_str()?, r)))
        .collect()
}

fn column<'a>(g: &'a Graph, id: &str) -> Option<&'a Value> {
    g.ledger
        .as_ref()?
        .as_array()?
        .iter()
        .find(|r| r[0] == "columns" && r[1] == id)
}

impl Graph {
    pub(super) fn screen_index(&self) -> Option<Vec<Value>> {
        let selected = self.pending_batch();
        let c = catalog();
        let mut out = vec![Value::Null];
        let mut timed = 0;
        let mut retime_blocked = 0;
        let mut skipped = 0;
        let mut rescued = 0;
        let cols = columns(self);
        for &rank in &selected.ranks {
            let id = &c.order[rank];
            let col = cols.get(id.as_str());
            let why = if let Some(t) = self.trials.get(id) {
                timed += 1;
                if let Some(reason) = held(t, id) {
                    retime_blocked += 1;
                    reason
                } else if col.is_some_and(|r| r[8][2].is_string() && r[8][1].is_null()) {
                    rescued += 1;
                    "reselected"
                } else {
                    continue;
                }
            } else if let Some(r) = col.filter(|r| self::skipped(r)) {
                skipped += 1;
                r[8][1].as_str()?
            } else {
                continue;
            };
            out.push(json!([rank + 1, why, ["work", ["screen", id]]]));
        }
        out[0] = json!({"selected":selected.ranks.len(),"timed":timed,"retime_blocked":retime_blocked,
            "fixed_hold":skipped,"unmeasured":selected.ranks.len()-timed-skipped,"reselected":rescued,
            "dispatch":false,"promote":false,"next":["work","gaps"]});
        Some(out)
    }

    pub(super) fn screen(&self, args: &[Value]) -> Option<Vec<Value>> {
        let [key] = args else { return None };
        let id = key.as_str()?;
        let item = catalog().items.get(id)?;
        let mut out = vec![];
        let row = column(self, id);
        let (a, b, subject, mode) = if let Some(t) = self.trials.get(id) {
            (
                extract(&t["before"])?,
                extract(&t["after"])?,
                json!(format!("trial/{}", t["subject"].as_str()?)),
                t["hold"].clone(),
            )
        } else if let Some(c) = row.filter(|c| skipped(c)) {
            let (a, b) = prepared(c)?;
            (a, b, c[5].clone(), json!("validation_only"))
        } else {
            return Some(vec![json!([
                "hold",
                if row.is_some() {
                    "compiler_only"
                } else {
                    "unmeasured"
                },
                id,
                ["work", id]
            ])]);
        };
        let reason = reject(id, a, b);
        out.push(json!([id,reason,mode,{"dispatch":false,"promote":false}]));
        out.push(json!(["subject", subject, ["links", subject]]));
        out.extend(explain(id, a, b));
        if let Some(r) = row.filter(|r| r.get(8).is_some()) {
            out.push(json!([
                "plan",
                r[8][0],
                "prior_106",
                r[8][2],
                r[8][3],
                ["work", ["columns", id]]
            ]));
        }
        out.push(json!([
            "decision",
            benefit::expected(id).id,
            item.check,
            ["worth", id]
        ]));
        if let Some(why) = reason {
            let next = if why == "regression" {
                "repair"
            } else if benefit::expected(id)
                .benefits
                .iter()
                .all(|&m| limit(m, a).is_null())
            {
                "baseline_saturated"
            } else {
                "change_candidate"
            };
            out.push(json!(["next", next, ["work", id]]));
        } else if self
            .trials
            .get(id)
            .is_some_and(|t| t["profile"].get("spread").is_some())
        {
            out.push(json!(["next", "inspect", ["work", ["spread", id]]]));
        }
        Some(out)
    }
}

#[cfg(test)]
mod tests;
