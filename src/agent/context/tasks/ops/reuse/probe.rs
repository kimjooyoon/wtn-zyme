use super::{R, Scan, Terms, Value, array, choose, compact, json, review};
use crate::agent::context::{
    Context, Retained,
    tasks::{Answer, Pending},
};
use crate::library::hash;

enum Stage {
    Read(Box<Scan>, Terms),
    Preview(Value),
}

pub(in crate::agent::context) struct Probe {
    pin: String,
    stage: Stage,
}

impl Probe {
    fn record(q: &Value, id: u32, scan: Scan, terms: Terms, mut p: Pending) -> R<Answer> {
        let requested = (1usize << scan.ids.len()) - 1;
        let seen = scan
            .offers()
            .iter()
            .enumerate()
            .fold(0, |mask, (i, r)| mask | (usize::from(r.bytes != 0) << i));
        let reason = if scan.done {
            "end"
        } else if requested == seen {
            "covered"
        } else if scan.pages == super::PAGES {
            "scan_cap"
        } else {
            "seek"
        };
        p.edges.push(json!([
            "projection",
            627,
            scan.pages,
            scan.args["min_earned"],
            seen,
            requested,
            reason
        ]));
        let (mut out, stage) = if !scan.done && requested != seen {
            let next = scan.pending().ok_or((31, 0))?;
            if next["state"] == "hold" {
                return Ok((vec![next], Retained::Lookup, p));
            }
            (next, Stage::Read(Box::new(scan), terms))
        } else {
            let pick = choose(scan.offers(), terms.unit, terms.limit, terms.cap);
            let plan = scan.plan(terms, pick);
            if plan["state"] != "prepare" {
                return Ok((vec![plan], Retained::Lookup, p));
            }
            let mut v = compact(plan.clone());
            for field in ["dispatch", "grant", "retry"] {
                v[field] = false.into();
            }
            (v, Stage::Preview(plan))
        };
        let pin = hash(&q["args"]);
        out["link"] = json!([id, pin]);
        p.edges.push(json!(["probe", id, pin, out["state"]]));
        Ok((vec![out], Retained::Probe(Box::new(Self { pin, stage })), p))
    }
}

impl Context {
    pub(in crate::agent::context) fn probe(&self, q: &Value, id: u32, args: &[Value]) -> R<Answer> {
        let mut p = Pending {
            count: 1,
            ..Pending::default()
        };
        if let [op, scope, ids, terms] = args
            && op == 5
        {
            let mut scan = Scan::start(scope, ids)?;
            let t = Terms::parse(terms)?;
            scan.args["min_earned"] = (t.unit + 1).min(1_000_000_000).into();
            return Probe::record(q, id, scan, t, p);
        }
        let [op, link, page] = args else {
            return Err((27, 0));
        };
        let [parent, pin] = array(link, 1)? else {
            return Err((27, 1));
        };
        let [request, body] = array(page, 2)? else {
            return Err((27, 2));
        };
        let record = self.record(parent)?;
        let Retained::Probe(state) = &record.retained else {
            return Err((36, 1));
        };
        if op != 6 || pin != &state.pin || body.get("ticket").is_some() {
            return Err((31, 1));
        }
        p.parents.insert(record.id);
        p.reused = 1;
        p.edges.push(json!(["probe_ref", record.id, pin]));
        match &state.stage {
            Stage::Read(scan, t) => {
                let mut scan = scan.as_ref().clone();
                scan.advance(page)?;
                Probe::record(q, id, scan, *t, p)
            }
            Stage::Preview(plan) => {
                if request != &plan["next"]["arguments"] {
                    return Err((31, 2));
                }
                p.edges.push(json!(["review", 627, 611, plan["mask"]]));
                Ok((vec![review(plan, body)?], Retained::Lookup, p))
            }
        }
    }
}
