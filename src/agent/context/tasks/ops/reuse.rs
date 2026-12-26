use super::{R, Value, array, json, pin};
use std::{cmp::Reverse, collections::BTreeSet};

const MAX: usize = 8;
const PAGES: usize = 16;

#[derive(Default, Clone, Copy)]
struct Offer {
    bytes: u64,
    earned: u64,
    gross: u64,
    fee: u64,
}

#[derive(Default, Clone, Copy)]
struct Pick {
    margin: u64,
    bytes: u64,
    mask: u64,
}

impl Pick {
    fn key(self) -> (u64, Reverse<u64>, Reverse<u64>) {
        (self.margin, Reverse(self.bytes), Reverse(self.mask))
    }
}

fn choose(rows: &[Offer], unit: u64, left: u64, space: u64) -> Pick {
    let Some((row, rest)) = rows.split_last() else {
        return Pick::default();
    };
    if left == 0 {
        return Pick::default();
    }
    let skip = choose(rest, unit, left, space);
    if row.earned <= unit || row.bytes > space {
        return skip;
    }
    let mut take = choose(rest, unit, left - 1, space - row.bytes);
    take.margin += row.earned - unit;
    take.bytes += row.bytes;
    take.mask += 1 << rest.len();
    if take.key() > skip.key() { take } else { skip }
}

fn word(v: &Value) -> R<&str> {
    v.as_str()
        .filter(|s| {
            (1..=256).contains(&s.len())
                && !s.contains(['#', '"'])
                && !s.chars().any(|c| c.is_whitespace() || c.is_control())
        })
        .ok_or((27, 0))
}

fn nat(v: &Value, max: u64) -> R<u64> {
    v.as_u64().filter(|n| *n <= max).ok_or((27, 0))
}

fn totals(v: &Value, gross: u64, fee: u64, earned: u64) -> bool {
    fee <= gross
        && earned <= gross - fee
        && v["gross"] == gross
        && v["fee"] == fee
        && v["net"] == gross - fee
        && v["earned"] == earned
}

fn stop(why: &str) -> Value {
    json!({"state":"hold","reason":why,"dispatch":false,"retry":false,"grant":false})
}

mod index;
mod probe;
pub(in crate::agent::context) use index::Snapshot;
pub(in crate::agent::context) use probe::Probe;
use std::sync::Arc;

#[derive(Clone, Copy)]
struct Terms {
    unit: u64,
    minimum: u64,
    limit: u64,
    cap: u64,
}

impl Terms {
    fn parse(terms: &Value) -> R<Self> {
        let [unit, minimum, limit, cap] = array(terms, 2)? else {
            return Err((27, 2));
        };
        Self::fields(unit, minimum, limit, cap)
    }
    fn fields(unit: &Value, minimum: &Value, limit: &Value, cap: &Value) -> R<Self> {
        let unit = nat(unit, 256_000_000_000)?;
        let minimum = nat(minimum, 32_768_000_000_000)?;
        let limit = nat(limit, MAX as u64)?;
        let cap = nat(cap, 1 << 20)?;

        if limit == 0 || cap == 0 {
            return Err((4, 2));
        }
        Ok(Self {
            unit,
            minimum,
            limit,
            cap,
        })
    }
}

#[derive(Clone)]
struct Scan {
    args: Value,
    ids: Vec<Value>,
    rows: [Offer; MAX],
    seen: BTreeSet<Arc<str>>,
    cursors: BTreeSet<Arc<str>>,
    day: Option<u64>,
    pages: usize,
    done: bool,
}

impl Scan {
    fn start(scope: &Value, allowed: &Value) -> R<Self> {
        let [who, source, start] = array(scope, 0)? else {
            return Err((27, 0));
        };
        let (who, source) = (word(who)?, word(source)?);
        if start != "latest" && !pin(start, &[64]) {
            return Err((27, 0));
        }
        let ids = array(allowed, 1)?;
        if !(1..=MAX).contains(&ids.len()) {
            return Err((4, 1));
        }
        for (i, id) in ids.iter().enumerate() {
            if word(id)? == source || ids[..i].contains(id) {
                return Err((27, i));
            }
        }

        Ok(Self {
            args: json!({"who":who,"source":source,"revision":start,"limit":64}),
            ids: ids.to_vec(),
            rows: [Offer::default(); MAX],
            seen: BTreeSet::new(),
            cursors: BTreeSet::new(),
            day: None,
            pages: 0,
            done: false,
        })
    }
    fn load(&mut self, observations: &Value) -> R<()> {
        let pages = array(observations, 3)?;
        if pages.len() > PAGES {
            return Err((4, 2));
        }
        for page in pages {
            self.advance(page)?;
        }
        Ok(())
    }
    fn advance(&mut self, page: &Value) -> R<()> {
        let i = self.pages;
        if self.done || i >= PAGES {
            return Err((31, i));
        }
        let args = &mut self.args;
        let (who, source) = (
            args["who"].as_str().unwrap(),
            args["source"].as_str().unwrap(),
        );
        let [request, body] = array(page, i)? else {
            return Err((27, i));
        };
        let revision = &body["revision"];
        let today = nat(&body["day"], u64::MAX)?;
        if request != args
            || body["source"] != source
            || body["who"] != who
            || !pin(revision, &[64])
            || (args["revision"] != "latest" && args["revision"] != *revision)
            || self.day.replace(today).is_some_and(|prior| prior != today)
        {
            return Err((31, i));
        }
        let items = array(&body["items"], i)?;
        let scanned = nat(&body["scanned"], 256)?;
        let skipped = nat(&body["skipped_programs"], 256)?;
        let floor = args["min_earned"].as_u64().unwrap_or(0);
        if items.len() > 64
            || items.len() as u64 + skipped > scanned
            || (floor > 0
                && (skipped != 0
                    || (!body["next_cursor"].is_null() && items.len() < 64 && scanned != 256)))
        {
            return Err((31, i));
        }
        let mut sum = Offer::default();
        for item in items {
            let id = word(&item["id"])?;
            let gross = nat(&item["gross"], 1_000_000_000)?;
            let fee = nat(&item["fee"], gross)?;
            let earned = nat(&item["earned"], gross - fee)?;
            if earned < floor
                || !self.seen.insert(Arc::from(id))
                || !totals(item, gross, fee, earned)
            {
                return Err((31, i));
            }
            sum.gross += gross;
            sum.fee += fee;
            sum.earned += earned;
            if let Some(at) = self.ids.iter().position(|v| v == id) {
                let bytes = ("reuse   \n".len() + id.len() + who.len() + source.len()) as u64;
                self.rows[at] = Offer {
                    bytes,
                    earned,
                    gross,
                    fee,
                };
            }
        }
        if !totals(body, sum.gross, sum.fee, sum.earned) {
            return Err((31, i));
        }
        args["revision"] = revision.clone();
        match body.get("next_cursor") {
            Some(Value::Null) => {
                self.done = true;
                self.seen.clear();
                self.cursors.clear();
            }
            Some(Value::String(cursor))
                if (1..=512).contains(&cursor.len())
                    && !cursor.chars().any(char::is_control)
                    && self.cursors.insert(Arc::from(cursor.as_str())) =>
            {
                args["cursor"] = cursor.as_str().into();
            }
            _ => return Err((31, i)),
        }

        self.pages += 1;
        Ok(())
    }
    fn pending(&self) -> Option<Value> {
        if self.done {
            return None;
        }
        if self.pages == PAGES {
            return Some(stop("scan_cap"));
        }
        Some(
            json!({"state":"read","next":{"name":"match_paid","arguments":self.args},"grant":false,"dispatch":false,"retry":false}),
        )
    }
    fn offers(&self) -> &[Offer] {
        &self.rows[..self.ids.len()]
    }
    fn plan(&self, terms: Terms, best: Pick) -> Value {
        let Terms {
            minimum,
            unit,
            limit,
            cap,
        } = terms;
        let args = &self.args;
        let (ids, rows, day, who, source) = (
            &self.ids,
            &self.rows,
            self.day,
            &args["who"],
            &args["source"],
        );
        if best.mask == 0 {
            return stop("no_fit");
        }
        if best.margin < minimum {
            let mut v = stop("min_margin");
            v["pick"] = json!([best.mask, best.margin, best.bytes]);
            return v;
        }
        let revision = &args["revision"];
        let mut chosen = Vec::new();
        let (mut gross, mut fee) = (0, 0);
        for (i, id) in ids.iter().enumerate() {
            if (best.mask >> i) & 1 == 1 {
                chosen.push(id);
                gross += rows[i].gross;
                fee += rows[i].fee;
            }
        }
        let cost = unit * chosen.len() as u64;
        json!({"state":"prepare","grant":false,"dispatch":false,"retry":false,
        "mask":best.mask,"source":source,"who":who,"day":day,"revision":revision,
        "gross":gross,"fee":fee,"earned":best.margin+cost,"event_bytes":best.bytes,"cost":cost,"margin":best.margin,
        "next":{"name":"reuse_exact","arguments":{"prepare":true,
            "if_revision":revision,"unit_cost":unit,"min_margin":minimum,"limit":limit,
            "max_event_bytes":cap,"candidates":chosen}}})
    }
}

pub(super) fn fit(scope: &Value, allowed: &Value, terms: &Value, observations: &Value) -> R<Value> {
    let mut scan = Scan::start(scope, allowed)?;
    let t = Terms::parse(terms)?;
    scan.load(observations)?;
    if let Some(next) = scan.pending() {
        return Ok(next);
    }
    Ok(scan.plan(t, choose(scan.offers(), t.unit, t.limit, t.cap)))
}

pub(super) fn review(plan: &Value, view: &Value) -> R<Value> {
    if plan["state"] != "prepare"
        || view["status"] != "preview"
        || view["eligible"] != true
        || view.get("ticket").is_some()
        || view.get("next_event_bytes").is_some()
        || [
            "revision",
            "day",
            "who",
            "gross",
            "fee",
            "earned",
            "cost",
            "margin",
            "event_bytes",
        ]
        .iter()
        .any(|k| view[*k] != plan[*k])
    {
        return Err((31, 0));
    }
    let want = array(&plan["next"]["arguments"]["candidates"], 0)?;
    let ids = array(&view["ids"], 1)?;
    let sources = array(&view["sources"], 2)?;
    let net = nat(&plan["gross"], u64::MAX)? - nat(&plan["fee"], u64::MAX)?;
    if view["net"] != net
        || view["free"] != net - nat(&plan["earned"], net)?
        || ids.len() != want.len()
        || view["scanned"] != want.len()
        || sources.len() != want.len()
        || !want.iter().all(|id| ids.contains(id))
        || !sources.iter().all(|s| *s == plan["source"])
    {
        return Err((31, 1));
    }
    Ok(
        json!({"state":"review","mask":plan["mask"],"revision":plan["revision"],
        "margin":plan["margin"],"event_bytes":plan["event_bytes"],"grant":false,"dispatch":false,"retry":false}),
    )
}

pub(super) fn compact(mut plan: Value) -> Value {
    if plan["state"] == "prepare" {
        return json!({"state":"prepare","pick":[plan["mask"],plan["margin"],plan["event_bytes"]],
            "next":plan["next"].take()});
    }
    plan
}
