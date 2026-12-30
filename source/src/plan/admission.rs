use super::{
    Key, catalog,
    screen::{self, Fixed},
    status::{self, Need},
};
use crate::{BTreeMap, BTreeSet, Graph, Value, hash, json};

mod select;
#[cfg(test)]
mod tests;

pub(crate) const FILE: &str = "wtn-zyme/source/src/plan/admission.rs";
pub(crate) const PROOF: (&str, &[u8]) = (
    "proof/ledger/admission.smt2",
    include_bytes!("../../../proof/ledger/admission.smt2"),
);

const _: () = assert!(super::benefit::FLOOR == 300 && super::benefit::PAGE == 4096);
const AXES: [Key; 3] = ["retime", "same_calls", "redesign"];
const STEPS: [Key; 5] = ["measure", "encode", "calls", "saturated", "missing"];

pub(crate) fn api() -> Value {
    json!([
        "work",
        "admission|[admission,id|repair]|[admission,plan,pin,ranks]|[admission,try,pin,offers]",
        "selected upper bounds prerequisites fixed reference Pareto no credit"
    ])
}

pub(super) fn bind(g: &mut Graph, node: &str) {
    if g.data.files.contains(FILE) {
        for path in [
            FILE,
            "wtn-zyme/source/src/plan/admission/select.rs",
            "wtn-zyme/source/src/plan/admission/tests.rs",
            "wtn-zyme/source/src/plan/status.rs",
            screen::FILE,
            "wtn-zyme/proof/ledger/admission.smt2",
        ] {
            if g.data.files.contains(path) {
                g.data.link(node, "checked_by", path);
            }
        }
    }
}

type Basis = (Fixed, Fixed);

fn level(id: &str, (before, after): Basis) -> usize {
    [after, [after[0], 0, 0], [0; 3]]
        .into_iter()
        .position(|best| screen::reject(id, before, best).is_none())
        .unwrap_or(3)
}

struct Task {
    rank: usize,
    id: Key,
    basis: Option<Basis>,
    level: usize,
    requires: Vec<usize>,
    missing: Vec<(Key, Key)>,
}

impl Task {
    fn step(&self) -> Key {
        if self.basis.is_none() {
            "collect"
        } else {
            STEPS[self.level]
        }
    }

    fn row(&self, bound: usize) -> Value {
        json!([
            self.rank,
            self.step(),
            STEPS[bound],
            ["work", ["admission", self.id]]
        ])
    }
}

struct Batch {
    pin: String,
    minimum: usize,
    tasks: Vec<Task>,
    closed: Vec<usize>,
}

fn basis(g: &Graph, cols: &BTreeMap<&str, &Value>, id: &str) -> Option<Option<Basis>> {
    if let Some(t) = g.trials.get(id) {
        return Some(Some((
            screen::extract(&t["before"])?,
            screen::extract(&t["after"])?,
        )));
    }
    if let Some(c) = cols.get(id).filter(|c| screen::skipped(c)) {
        return screen::prepared(c).map(Some);
    }
    Some(None)
}

fn close(tasks: &[Task], offers: &BTreeSet<usize>) -> Vec<usize> {
    let mut out = Vec::with_capacity(tasks.len());
    for t in tasks {
        let mut cap = if !t.missing.is_empty() {
            4
        } else if offers.contains(&t.rank) {
            0
        } else {
            t.level
        };
        for &p in &t.requires {
            cap = cap.max(out[p]);
        }
        out.push(cap);
    }
    out
}

fn counts(levels: impl IntoIterator<Item = usize>) -> [usize; 3] {
    let mut out = [0; 3];
    for k in levels {
        for n in out.iter_mut().skip(k) {
            *n += 1;
        }
    }
    out
}

impl Batch {
    fn load(g: &Graph) -> Option<Self> {
        let c = catalog();
        let batch = g.pending_batch();
        let minimum = usize::try_from(batch.summary["minimum"].as_u64()?).ok()?;
        let live = |k: &str| g.inventory.live.contains_key(k);
        let checked = |id: &str| {
            g.data
                .edges
                .range((id.to_string(), String::new(), String::new())..)
                .take_while(|(k, _, _)| k == id)
                .any(|(_, r, file)| {
                    matches!(r.as_str(), "test" | "checked_by") && g.data.files.contains(file)
                })
        };
        let cols = screen::columns(g);
        let mut index = BTreeMap::new();
        let mut tasks = Vec::with_capacity(batch.ranks.len());
        for i in batch.ranks {
            let id = c.order[i].as_str();
            let basis = basis(g, &cols, id)?;
            let level = basis.map_or(0, |b| level(id, b));
            let mut missing = Vec::new();
            let mut requires = Vec::new();
            if !live(id) {
                missing.push(("implementation", id));
            }
            if !checked(id) {
                missing.push(("test", id));
            }
            status::prerequisites(id, live, |need| match need {
                Need::Live(k) => missing.push(("live", k)),
                Need::Done(k) if !g.inventory.verified.contains(k) => {
                    if let Some(&p) = index.get(k) {
                        requires.push(p);
                    } else {
                        missing.push(("outside", k));
                    }
                }
                _ => {}
            });
            requires.sort_unstable();
            requires.dedup();
            index.insert(id, tasks.len());
            tasks.push(Task {
                rank: i + 1,
                id,
                basis,
                level,
                requires,
                missing,
            });
        }
        let closed = close(&tasks, &BTreeSet::new());
        let mut pin = hash(&serde_json::to_vec(&("admission/1", &g.epoch, &c.anchor)).ok()?);
        pin.truncate(32);
        Some(Self {
            pin,
            minimum,
            tasks,
            closed,
        })
    }

    fn report(&self) -> Value {
        let selected = self.tasks.len();
        let upper = counts(self.closed.iter().copied());
        json!({"selected":selected,"minimum":self.minimum,"axes":AXES,
          "raw":counts(self.tasks.iter().map(|t|t.level)),"upper":upper,
          "missing":upper.map(|n|selected-n),
          "unknown":self.tasks.iter().filter(|t|t.basis.is_none()).count(),
          "next":["work","admission"]})
    }

    fn index(&self) -> Vec<Value> {
        let n = self.tasks.len();
        let mut out = vec![
            json!([
                "upper",
                "selected",
                n,
                "minimum",
                self.minimum,
                "unknown",
                self.tasks.iter().filter(|t| t.basis.is_none()).count()
            ]),
            json!(["pin", self.pin]),
            json!([
                "fixed_reference",
                "optimistic_unknown",
                "dispatch",
                false,
                "promote",
                false
            ]),
            json!(["envelope", AXES]),
            json!(["raw", counts(self.tasks.iter().map(|t| t.level))]),
            json!(["closed", counts(self.closed.iter().copied())]),
            json!([
                "missing",
                counts(self.closed.iter().copied()).map(|k| n - k)
            ]),
            json!(["work", ["admission", "repair"]]),
            json!(["plan", "pin", "ranks1"]),
            json!(["try", "pin", [["rank1", ["calls", "bytes", "errors"]]]]),
        ];
        for (t, &bound) in self.tasks.iter().zip(&self.closed) {
            if t.level > 0 || t.basis.is_none() || !t.missing.is_empty() {
                out.push(t.row(bound));
            }
        }
        out
    }

    fn detail(&self, idx: usize) -> Vec<Value> {
        let task = &self.tasks[idx];
        let mut out = vec![
            json!([task.rank, task.id, task.step(), STEPS[self.closed[idx]]]),
            json!(["pin", self.pin]),
            json!(["calls_bytes_errors", task.basis]),
            json!(["work", ["screen", task.id]]),
            json!(["worth", task.id]),
            json!(["work", ["admission", "plan", self.pin, [task.rank]]]),
        ];
        for (r, id) in &task.missing {
            out.push(json!(["missing", r, id]));
        }
        for &k in &task.requires {
            out.push(json!([
                "requires",
                self.tasks[k].rank,
                STEPS[self.closed[k]]
            ]));
        }
        out
    }

    fn position(&self, key: &Value) -> Option<usize> {
        if let Some(id) = key.as_str() {
            return self.tasks.iter().position(|t| t.id == id);
        }
        let rank = usize::try_from(key.as_u64()?).ok()?;
        self.tasks.binary_search_by_key(&rank, |t| t.rank).ok()
    }
}

pub(crate) fn summary(g: &Graph) -> Option<Value> {
    Some(Batch::load(g)?.report())
}

pub(super) fn query(g: &Graph, args: &[Value]) -> Option<Vec<Value>> {
    let b = Batch::load(g)?;
    match args {
        [] => Some(b.index()),
        [op] if op == "repair" => Some(b.repair()),
        [key] => Some(b.detail(b.position(key)?)),
        [op, pin, rows] if matches!(op.as_str(), Some("plan" | "try")) => {
            if pin.as_str()? != b.pin {
                return Some(vec![json!(["hold", "stale", ["work", "admission"]])]);
            }
            let rows = rows.as_array()?;
            if rows.is_empty() || rows.len() > (2 * b.tasks.len()).max(32) {
                return None;
            }
            if op == "plan" {
                b.plan(rows)
            } else {
                b.select(rows)
            }
        }
        _ => None,
    }
}
