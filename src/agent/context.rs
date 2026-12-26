use super::Agent;
use crate::{Plan, R, library::array};
use serde_json::{Value, json};
use std::collections::VecDeque;

mod calls;
mod image;
mod tasks;

impl Agent {
    pub(super) fn export_events(&self, id: &Value) -> R<Value> {
        let ctx = self.context.as_ref().ok_or((36, 0))?;
        let Retained::Packet(data) = &ctx.record(id)?.retained else {
            return Err((36, 0));
        };
        serde_json::from_slice(data).map_err(|_| (13, 0))
    }
    pub(super) fn project(&mut self, args: &[Value]) -> R<Value> {
        let (reply, index) = calls::impact::project(args)?;
        if let Some(index) = index {
            self.context.get_or_insert_with(Default::default).impact = Some(index);
        }
        Ok(reply)
    }
}

const SLOTS: usize = 8;
const MIN: u64 = 112;
const MAX: u64 = 4096;
const WINDOW: u64 = 1 << 24;

struct Program {
    plan: std::sync::Arc<Plan>,
    examples: Vec<Value>,
}

enum Retained {
    Task(Box<Value>),
    Program(Box<Program>),
    Feedback(Vec<Value>),
    Pattern(Box<crate::target::Pattern>),
    Packet(Vec<u8>),
    Lookup,
    Image,
    Data,
}

struct Record {
    id: u32,
    rows: Vec<Value>,
    retained: Retained,
}

pub(super) struct Context {
    left: u64,
    reserve: u64,
    serial: u32,
    cache: VecDeque<Record>,
    lookups: VecDeque<Record>,
    impact: Option<Box<calls::impact::Index>>,
    history: tasks::History,
}

impl Default for Context {
    fn default() -> Self {
        Self {
            left: 4096,
            reserve: 0,
            serial: 0,
            cache: VecDeque::new(),
            lookups: VecDeque::new(),
            impact: None,
            history: tasks::History::default(),
        }
    }
}

fn count(q: &Value, name: &str, default: u64, max: u64) -> R<u64> {
    match q.get(name) {
        None => Ok(default),
        Some(v) => v.as_u64().filter(|&n| n <= max).ok_or((27, 0)),
    }
}

fn cost(v: &Value) -> u64 {
    let content = serde_json::to_string(v).unwrap();
    serde_json::to_vec(&content).unwrap().len() as u64 + 5
}

impl Context {
    fn record(&self, id: &Value) -> R<&Record> {
        let n = id.as_u64().ok_or((36, 0))?;
        self.cache
            .iter()
            .chain(&self.lookups)
            .find(|r| r.id as u64 == n)
            .ok_or((36, 0))
    }

    fn args(&self, q: &Value) -> R<Value> {
        let Some(args) = q.get("args") else {
            return Ok(json!([]));
        };
        if !args.is_object() {
            return Ok(args.clone());
        }
        let rec = self.record(&args["get"])?;
        if args
            .as_object()
            .unwrap()
            .keys()
            .any(|k| !matches!(k.as_str(), "get" | "col"))
        {
            return Err((27, 0));
        }
        if let Some(col) = args.get("col") {
            let k = col
                .as_u64()
                .and_then(|v| usize::try_from(v).ok())
                .ok_or((27, 0))?;
            let mut result = Vec::with_capacity(rec.rows.len());
            for (i, row) in rec.rows.iter().enumerate() {
                let v = row.get(k).and_then(Value::as_u64).ok_or((25, i))?;
                result.push(json!([v]));
            }
            Ok(Value::Array(result))
        } else {
            Ok(Value::Array(rec.rows.clone()))
        }
    }

    fn page(&self, r: &Record, start: usize, take: usize, cap: u64) -> R<Value> {
        let n = r.rows.len();
        if start > n {
            return Err((25, start));
        }
        let end = (start + take).min(n);
        let render = |k: usize| {
            let mut v = json!({"ref":r.id,"n":n,"left":self.left,"data":&r.rows[start..k]});
            if k < n {
                v["next"] = json!({"get":r.id,"from":k})
            }
            v
        };
        if take == 0 {
            return Ok(json!({"ref":r.id,"n":n,"left":self.left}));
        }
        if start == n {
            return Ok(render(n));
        }
        if end == n && cost(&render(n)) <= cap {
            return Ok(render(n));
        }
        let mut lo = start;
        let mut hi = end;
        while lo < hi {
            let mid = lo + (hi - lo).div_ceil(2);
            if cost(&render(mid)) <= cap {
                lo = mid
            } else {
                hi = mid - 1
            }
        }
        if lo == start {
            return Ok(
                json!({"next":{"get":r.id,"from":start,"tokens":cost(&render(start+1))},"left":self.left}),
            );
        }
        Ok(render(lo))
    }

    fn answer(&mut self, agent: &Agent, q: &Value, cap: u64) -> R<Value> {
        let map = q.as_object().ok_or((27, 0))?;
        if map.keys().any(|s| {
            !matches!(
                s.as_str(),
                "q" | "call"
                    | "ref"
                    | "args"
                    | "get"
                    | "from"
                    | "take"
                    | "tokens"
                    | "remaining"
                    | "reserve"
            )
        }) || ["q", "call", "get"]
            .iter()
            .filter(|k| map.contains_key(**k))
            .count()
            > 1
            || (!map.contains_key("call") && (map.contains_key("args") || map.contains_key("ref")))
            || (map.contains_key("from") && !map.contains_key("get"))
        {
            return Err((27, 0));
        }
        let take = count(q, "take", 12, 64)? as usize;
        if let Some(id) = q.get("get") {
            let start = count(q, "from", 0, 4096)? as usize;
            let rec = self.record(id)?;
            let page = self.page(rec, start, take, cap)?;
            if cost(&page) <= cap {
                self.history.delivered(rec.id, start, &page);
            }
            return Ok(page);
        }
        let id = self.serial.checked_add(1).ok_or((4, 0))?;
        let (rows, retained, pending) = if q["call"] == "task" {
            self.task(q, id)?
        } else {
            let (rows, retained) = self.dispatch(agent, q, id)?;
            (rows, retained, tasks::Pending::default())
        };
        let encoded = serde_json::to_vec(&rows).unwrap();
        if rows.len() > 4096 || encoded.len() > 1 << 18 {
            return Err((4, rows.len()));
        }
        let rec = Record { id, rows, retained };
        let result = self.page(&rec, 0, take, cap)?;
        if cost(&result) > cap {
            return Err((4, 0));
        }
        self.history.publish(&rec, q, &encoded, pending);
        self.history.delivered(id, 0, &result);
        self.remember(rec);
        Ok(result)
    }

    fn remember(&mut self, rec: Record) {
        let (cache, limit) = if matches!(rec.retained, Retained::Lookup) {
            (&mut self.lookups, 2)
        } else {
            (&mut self.cache, SLOTS)
        };
        if cache.len() == limit {
            cache.pop_front();
        }
        self.serial = rec.id;
        cache.push_back(rec);
    }

    fn submit(&mut self, agent: &Agent, q: &Value) -> Value {
        let (Ok(left), Ok(reserve)) = (
            count(q, "remaining", self.left, WINDOW),
            count(q, "reserve", self.reserve, WINDOW),
        ) else {
            return Value::Null;
        };
        let room = left.saturating_sub(reserve);
        let Ok(want) = count(q, "tokens", (room / 4).clamp(MIN, 384), u64::MAX) else {
            return Value::Null;
        };
        let cap = want.min(MAX).min(room);
        self.left = left;
        self.reserve = reserve;
        let mut out = if cap < MIN {
            json!({"need":MIN,"left":left})
        } else if serde_json::to_vec(q).unwrap().len() > 1 << 18 {
            json!({"fault":4,"left":left})
        } else {
            self.answer(agent, q, cap).unwrap_or_else(|(e, i)| {
                static ERRORS: std::sync::OnceLock<Value> = std::sync::OnceLock::new();
                let names=ERRORS.get_or_init(||serde_json::from_str::<Value>(include_str!("../../abi.json")).unwrap()["errors"].take());
                let mut error = json!({"fault":names[e as usize],"at":i.min(1<<24),"left":left});
                if let Some(name) = q["call"].as_str().filter(|s| {
                    s.len() <= 24 && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
                }) {
                    error["next"] = json!({"q":name});
                    if cost(&error)>cap {error.as_object_mut().unwrap().remove("next");}
                }
                error
            })
        };
        let charge = cost(&out);
        if charge > cap {
            return Value::Null;
        }
        self.left -= charge;
        out["left"] = json!(self.left);
        out
    }
}

impl Agent {
    pub fn tool(&mut self, q: &Value) -> Value {
        let mut ctx = self.context.take().unwrap_or_default();
        let out = ctx.submit(self, q);
        self.context = Some(ctx);
        out
    }
}
