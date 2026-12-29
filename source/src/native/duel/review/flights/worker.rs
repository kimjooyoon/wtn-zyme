use super::{Path, Result, Value, answer, exchange, framing, hash, json, market, peak, record};
use wtn_zyme::recovery::{ReadPlan, Review};

pub(super) fn individual(
    host: &Value,
    reviews: &[Value],
    events: &[Value],
) -> Result<(Vec<Value>, Vec<Option<usize>>)> {
    let mut queries = Vec::new();
    let mut slots = Vec::with_capacity(events.len());
    let mut left = 8usize << 20;
    for event in events {
        let [row, observation, rest @ ..] = event.as_array().ok_or("event")?.as_slice() else {
            return Err("event".into());
        };
        let source = reviews
            .get(row.as_u64().ok_or("review")? as usize)
            .ok_or("review")?;
        let query =
            Review::compile(host, &source[0]).and_then(|r| r.resume(&source[1], observation));
        let allowed = match rest {
            [] => None,
            [a] => Some(a.as_array().ok_or("actions")?),
            _ => return Err("actions".into()),
        };
        if let Some(read) = query.filter(|q| allowed.is_none_or(|a| a.contains(q))) {
            left = left
                .checked_sub(serde_json::to_vec(&read)?.len())
                .ok_or("volume")?;
            slots.push(Some(queries.len()));
            queries.push(read);
        } else {
            slots.push(None);
        }
    }
    Ok((queries, slots))
}

pub(super) fn call(
    bin: &Path,
    queries: &[Value],
    image: &[u8],
    revision: &Value,
) -> Result<Vec<Value>> {
    if queries.is_empty() || queries.len() > 4096 {
        return Err("flight_count".into());
    }
    let mut bytes = framing::start()?;
    for (i, query) in queries.iter().enumerate() {
        if !matches!(query["name"].as_str(), Some("receipts" | "earnings"))
            || !query.as_object().is_some_and(|v| v.len() == 2)
            || !query["arguments"].is_object()
        {
            return Err("flight_effect".into());
        }
        serde_json::to_writer(
            &mut bytes,
            &json!({"jsonrpc":"2.0","id":i+1,"method":"tools/call","params":query}),
        )?;
        bytes.push(b'\n');
        if bytes.len() > 8 << 20 {
            return Err("flight_volume".into());
        }
    }
    let cmd = market::checked(&std::env::current_dir()?, bin, image)?;
    let out = exchange(cmd, &bytes)?;
    let mut lines = out
        .strip_suffix(b"\n")
        .ok_or("flight_partial")?
        .split(|&c| c == b'\n');
    if record::record(lines.next().ok_or("initialization")?)? != answer::initialization() {
        return Err("flight_init".into());
    }
    let mut pages = Vec::with_capacity(queries.len());
    for i in 1..=queries.len() {
        let mut reply = record::record(lines.next().ok_or("flight_short")?)?;
        let page = reply
            .pointer_mut("/result/structuredContent")
            .ok_or("flight_result")?
            .take();
        if page["revision"] != *revision
            || reply
                != json!({"jsonrpc":"2.0","id":i,"result":{
                    "structuredContent":null,"content":[{"type":"text","text":serde_json::to_string(&page)?}]
                }})
        {
            return Err("flight_reply".into());
        }
        pages.push(page);
    }
    if lines.next().is_some() {
        return Err("flight_long".into());
    }
    Ok(pages)
}

fn finish(queries: &[Value], slots: &[Option<usize>], pages: &[Value]) -> Result<()> {
    let marks = queries
        .iter()
        .zip(pages)
        .map(|v| serde_json::to_vec(&v).map(|b| hash(&b)))
        .collect::<std::result::Result<Vec<_>, _>>()?;
    let outcome = slots
        .iter()
        .map(|i| i.map(|j| &marks[j]))
        .collect::<Vec<_>>();
    let reads = serde_json::to_vec(queries)?;
    println!(
        "{}",
        json!([
            [queries.len(), reads.len(), hash(&reads)],
            hash(&serde_json::to_vec(&outcome)?),
            peak()?
        ])
    );
    Ok(())
}

pub(super) fn run(bin: &Path, candidate: bool, payload: &Value) -> Result<()> {
    let (binding, saved, reviews, events) = match payload.as_array().ok_or("input")?.as_slice() {
        [op, b, reviews, events] if op == 72 => (b, None, reviews, events),
        [op, b, seal, approvals, events] if candidate && op == 75 => {
            (b, Some(seal), approvals, events)
        }
        _ => return Err("input".into()),
    };
    let image = market::mixed();
    if *binding != json!([[hash(b""), "buyer"], hash(&image)]) {
        return Err("flight_binding".into());
    }
    if candidate {
        let plan = match saved {
            None => ReadPlan::compile(binding, reviews, events),
            Some(seal) => ReadPlan::restore(binding, seal, reviews, events),
        }
        .map_err(|_| "flight_program")?;
        let queries = plan.reads(binding).ok_or("flight_host")?;
        let pages = call(bin, queries, &image, &binding[1])?;
        let observed = queries.iter().zip(&pages).collect::<Vec<_>>();
        let slots = plan.route(binding, &observed).ok_or("flight_route")?;
        finish(queries, slots, &pages)
    } else {
        let events = events
            .as_array()
            .filter(|v| v.len() <= 4096)
            .ok_or("events")?;
        let reviews = reviews
            .as_array()
            .filter(|v| v.len() <= 256)
            .ok_or("reviews")?;
        let (queries, slots) = individual(&binding[0], reviews, events)?;
        let pages = call(bin, &queries, &image, &binding[1])?;
        finish(&queries, &slots, &pages)
    }
}
