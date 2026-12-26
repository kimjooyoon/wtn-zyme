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

pub(super) fn fit(scope: &Value, allowed: &Value, terms: &Value, observations: &Value) -> R<Value> {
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
    let [unit, minimum, limit, cap] = array(terms, 2)? else {
        return Err((27, 2));
    };
    let unit = nat(unit, 256_000_000_000)?;
    let minimum = nat(minimum, 32_768_000_000_000)?;
    let limit = nat(limit, MAX as u64)?;
    let cap = nat(cap, 1 << 20)?;
    let pages = array(observations, 3)?;
    if limit == 0 || cap == 0 || pages.len() > PAGES {
        return Err((4, 2));
    }
    let mut args = json!({"who":who,"source":source,"revision":start,"limit":64});
    let mut rows = [Offer::default(); MAX];
    let mut seen = BTreeSet::new();
    let mut cursors = BTreeSet::new();
    let mut day = None;
    let mut done = false;
    for (i, page) in pages.iter().enumerate() {
        let [request, body] = array(page, i)? else {
            return Err((27, i));
        };
        let revision = &body["revision"];
        let today = nat(&body["day"], u64::MAX)?;
        if done
            || request != &args
            || body["source"] != source
            || body["who"] != who
            || !pin(revision, &[64])
            || (args["revision"] != "latest" && args["revision"] != *revision)
            || day.replace(today).is_some_and(|prior| prior != today)
        {
            return Err((31, i));
        }
        let items = array(&body["items"], i)?;
        let scanned = nat(&body["scanned"], 256)?;
        if items.len() > 64 || items.len() as u64 + nat(&body["skipped_programs"], 256)? > scanned {
            return Err((31, i));
        }
        let mut sum = Offer::default();
        for item in items {
            let id = word(&item["id"])?;
            let gross = nat(&item["gross"], 1_000_000_000)?;
            let fee = nat(&item["fee"], gross)?;
            let earned = nat(&item["earned"], gross - fee)?;
            if !seen.insert(id) || !totals(item, gross, fee, earned) {
                return Err((31, i));
            }
            sum.gross += gross;
            sum.fee += fee;
            sum.earned += earned;
            if let Some(at) = ids.iter().position(|v| v == id) {
                let bytes = ("reuse   \n".len() + id.len() + who.len() + source.len()) as u64;
                rows[at] = Offer {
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
            Some(Value::Null) => done = true,
            Some(Value::String(cursor))
                if (1..=512).contains(&cursor.len())
                    && !cursor.chars().any(char::is_control)
                    && cursors.insert(cursor) =>
            {
                args["cursor"] = cursor.as_str().into();
            }
            _ => return Err((31, i)),
        }
    }
    if !done {
        if pages.len() == PAGES {
            return Ok(stop("scan_cap"));
        }
        return Ok(
            json!({"state":"read","next":{"name":"match_paid","arguments":args},
            "grant":false,"dispatch":false,"retry":false}),
        );
    }
    let best = choose(&rows[..ids.len()], unit, limit, cap);
    if best.mask == 0 {
        return Ok(stop("no_fit"));
    }
    if best.margin < minimum {
        let mut v = stop("min_margin");
        v["pick"] = json!([best.mask, best.margin, best.bytes]);
        return Ok(v);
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
    Ok(
        json!({"state":"prepare","grant":false,"dispatch":false,"retry":false,
        "mask":best.mask,"source":source,"who":who,"day":day,"revision":revision,
        "gross":gross,"fee":fee,"earned":best.margin+cost,"event_bytes":best.bytes,"cost":cost,"margin":best.margin,
        "next":{"name":"reuse_exact","arguments":{"prepare":true,
            "if_revision":revision,"unit_cost":unit,"min_margin":minimum,"limit":limit,
            "max_event_bytes":cap,"candidates":chosen}}}),
    )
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
