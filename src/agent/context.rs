use super::Agent;
use crate::{Plan, R, library::array};
use serde_json::{Value, json};
use std::borrow::Cow;
use std::collections::VecDeque;

mod calls;
mod fragment;
mod image;
mod page;
use page::Reply;
mod tasks;
pub(super) use tasks::bundle::bundle;

impl Agent {
    pub fn stream_bundle(bytes: &[u8]) -> Option<Vec<u8>> {
        tasks::bundle::stream(bytes)
    }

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
    Probe(Box<tasks::Probe>),
    Reuse(Box<tasks::Snapshot>),
    Task(Box<Value>),
    Program(Box<Program>),
    Feedback(Vec<Value>),
    Pattern(Box<crate::target::Pattern>),
    Packet(Vec<u8>),
    Lookup,
    Edges(calls::capabilities::Edges),
    Image,
    Data,
}

struct Record {
    id: u32,
    rows: Vec<Value>,
    retained: Retained,
    fragment: Option<Box<fragment::Cursor>>,
}

impl Record {
    fn len(&self) -> usize {
        match &self.retained {
            Retained::Edges(edges) => edges.len(),
            _ => self.rows.len(),
        }
    }

    fn row(&self, i: usize) -> Option<Cow<'_, Value>> {
        match &self.retained {
            Retained::Edges(edges) => edges.row(i).map(Cow::Owned),
            _ => self.rows.get(i).map(Cow::Borrowed),
        }
    }

    fn arguments(&self) -> R<Cow<'_, [Value]>> {
        if let Retained::Edges(edges) = &self.retained {
            if edges.len() > 4096 {
                return Err((4, edges.len()));
            }
            let rows: Vec<_> = (0..edges.len()).map(|i| edges.row(i).unwrap()).collect();
            if serde_json::to_vec(&rows).unwrap().len() > 1 << 18 {
                return Err((4, edges.len()));
            }
            Ok(Cow::Owned(rows))
        } else {
            Ok(Cow::Borrowed(&self.rows))
        }
    }

    fn new(id: u32, rows: Vec<Value>, retained: Retained) -> Self {
        Self {
            id,
            rows,
            retained,
            fragment: None,
        }
    }
}

pub(super) struct Context {
    left: u64,
    reserve: u64,
    serial: u32,
    cache: VecDeque<Record>,
    lookups: VecDeque<Record>,
    impact: Option<Box<calls::impact::Index>>,
    history: tasks::History,
    profile: Option<Box<crate::checks::supply::claims::Profile>>,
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
            profile: None,
        }
    }
}

fn count(q: &Value, name: &str, default: u64, max: u64) -> R<u64> {
    match q.get(name) {
        None => Ok(default),
        Some(v) => v.as_u64().filter(|&n| n <= max).ok_or((27, 0)),
    }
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
        let rows = rec.arguments()?;
        if let Some(col) = args.get("col") {
            let k = col
                .as_u64()
                .and_then(|v| usize::try_from(v).ok())
                .ok_or((27, 0))?;
            let mut result = Vec::with_capacity(rows.len());
            for (i, row) in rows.iter().enumerate() {
                let v = row.get(k).and_then(Value::as_u64).ok_or((25, i))?;
                result.push(json!([v]));
            }
            Ok(Value::Array(result))
        } else {
            Ok(Value::Array(rows.into_owned()))
        }
    }

    fn answer(&mut self, agent: &Agent, q: &Value, cap: u64) -> R<Reply> {
        let map = q.as_object().ok_or((27, 0))?;
        if map.keys().any(|s| {
            !matches!(
                s.as_str(),
                "q" | "call"
                    | "ref"
                    | "args"
                    | "get"
                    | "from"
                    | "at"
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
            || (map.contains_key("at") && (!map.contains_key("from") || map.contains_key("take")))
        {
            return Err((27, 0));
        }
        let take = count(q, "take", 12, 64)? as usize;
        if let Some(id) = q.get("get") {
            let rec = self.record(id)?;
            let start = count(q, "from", 0, rec.len().max(4096) as u64)? as usize;
            if q.get("at").is_some() {
                let at = count(q, "at", 0, 1 << 18)? as usize;
                return self.fragment(id, start, at, cap);
            }
            let page = self.page(rec, start, take, cap)?;
            if page.charge <= cap {
                self.history.delivered(rec.id, start, &page.value);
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
        let rec = Record::new(id, rows, retained);
        let result = self.page(&rec, 0, take, cap)?;
        if result.charge > cap {
            return Err((4, 0));
        }
        self.history.publish(&rec, q, &encoded, pending);
        self.history.delivered(id, 0, &result.value);
        self.remember(rec);
        Ok(result)
    }

    fn remember(&mut self, rec: Record) {
        let (cache, limit) = if matches!(rec.retained, Retained::Lookup | Retained::Edges(_)) {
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
        let Reply { mut value, charge } = if cap < MIN {
            Reply::measure(json!({"need":MIN,"left":left}))
        } else if serde_json::to_vec(q).unwrap().len() > 1 << 18 {
            Reply::measure(json!({"fault":4,"left":left}))
        } else {
            self.answer(agent, q, cap).unwrap_or_else(|(e, i)| {
                static ERRORS: std::sync::OnceLock<Value> = std::sync::OnceLock::new();
                let names=ERRORS.get_or_init(||serde_json::from_str::<Value>(include_str!("../../abi.json")).unwrap()["errors"].take());
                let mut error = json!({"fault":names[e as usize],"at":i.min(1<<24),"left":left});
                if let Some(name) = q["call"].as_str().filter(|s| {
                    s.len() <= 24 && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
                }) {
                    error["next"] = if name == "task" && q["args"][0] == "claim" {
                        json!({"q":if e==28 {"?claim_origin"} else {"?claim_profile"}})
                    } else {json!({"q":name})};
                    let mut reply=Reply::measure(error);
                    if reply.charge<=cap {return reply}
                    reply.value.as_object_mut().unwrap().remove("next");
                    error=reply.value;
                }
                Reply::measure(error)
            })
        };
        if charge > cap {
            return Value::Null;
        }
        self.left -= charge;
        value["left"] = json!(self.left);
        value
    }
}

impl Agent {
    pub fn bind_claim_profile(&mut self, bytes: &[u8], expected: &str) -> R<()> {
        let ctx = self.context.get_or_insert_with(Default::default);
        if ctx.profile.is_some() || self.certified {
            return Err((18, 0));
        }
        ctx.profile = Some(Box::new(crate::checks::supply::claims::Profile::decode(
            bytes, expected,
        )?));
        Ok(())
    }

    pub fn tool(&mut self, q: &Value) -> Value {
        let mut ctx = self.context.take().unwrap_or_default();
        let out = ctx.submit(self, q);
        self.context = Some(ctx);
        out
    }
}
