use super::{Path, Result, Value, hash, json, market, peak, worker};
use std::os::unix::fs::FileExt;
use wtn_zyme::{
    Agent,
    recovery::{ReadPlan, Review, reconcile, replay_images},
};

fn snapshot(image: &[u8]) -> Result<Vec<u8>> {
    let file = market::pinned(&std::env::current_dir()?.join("market.deals"), image)?;
    let mut copy = vec![0; image.len()];
    file.read_exact_at(&mut copy, 0)?;
    Ok(copy)
}

fn alter(page: &mut Value, anchor: &mut Value, kind: &Value) -> Result<()> {
    match kind.as_u64() {
        Some(0) => {}
        Some(1) => page["next_cursor"] = json!("more"),
        Some(2) => page["positions"] = json!([0, 1]),
        Some(3) => page["positions"] = json!([0, 1, 9]),
        Some(4) => page["rows"][0][0] = json!(22),
        Some(5) => page["rows"][0][1] = json!(1),
        Some(6) => page["rows"][0][2] = json!(20),
        Some(7) => anchor[0] = json!(hash(b"other")),
        Some(8) => page["positions"] = json!([0, 1, 1]),
        _ => return Err("close_fault".into()),
    }
    Ok(())
}

fn scalar(host: &Value, input: &Value, entry: &Value) -> Result<Value> {
    let args = json!([host, input[0], input[1], entry[1], entry[2]]);
    let task = |op: &str, extra: Option<&Value>| -> Result<Value> {
        let mut a = args.clone();
        if let Some(v) = extra {
            a.as_array_mut().ok_or("args")?.push(v.clone());
        }
        Agent::preview_task(&json!(op), &a).map_err(|_| "close_scalar".into())
    };
    let mut join = task("receipt_join", None)?;
    if join[0].is_null() {
        return Ok(Value::Null);
    }
    let rows = task("receipt_rows", None)?;
    let mut errors = task("receipt_errors", Some(&entry[3]))?;
    let mut replay = task("receipt_replay", Some(&entry[4]))?;
    if rows[0] != errors[0]["payment"]
        || errors[0]["retry"] != false
        || replay[0]["retry"] != false
        || replay[0]["dispatch"] != false
        || errors[0]["dispatch"] != false
    {
        return Err("close_scalar_mismatch".into());
    }
    if !entry[4].is_null() && replay[0]["record"].is_null() {
        return Ok(Value::Null);
    }
    let Value::Array(mut data) = rows else {
        return Err("rows".into());
    };
    let payouts = data.split_off(1);
    Ok(Value::Array(vec![
        join[0].take(),
        data[0].take(),
        Value::Array(payouts),
        errors[0]["diagnostics"].take(),
        replay[0]["record"].take(),
    ]))
}

fn marks(values: &[Value], slots: &[Option<usize>]) -> Result<String> {
    let digests = values
        .iter()
        .map(|v| serde_json::to_vec(v).map(|b| hash(&b)))
        .collect::<std::result::Result<Vec<_>, _>>()?;
    let ids = slots
        .iter()
        .map(|i| i.and_then(|n| digests.get(n)).ok_or("close_slot"))
        .collect::<std::result::Result<Vec<_>, _>>()?;
    Ok(hash(&serde_json::to_vec(&ids)?))
}

fn quarantine(
    original: &[u8],
    a: &[u8],
    b: &[u8],
    payload: &Value,
    frame: Option<&Value>,
) -> Result<Value> {
    let mut changed = a.to_vec();
    changed.push(b'!');
    let mut torn = b.to_vec();
    torn.pop().ok_or("close_empty")?;
    let mut offsets = Vec::new();
    for (first, second) in [
        (changed.as_slice(), b),
        (changed.as_slice(), torn.as_slice()),
    ] {
        let attestation = replay_images(original, first, second);
        if let Some(frame) = frame {
            let mut invalid = frame.clone();
            invalid[5] = attestation.clone();
            if reconcile(&invalid) != Err((31, 5)) {
                return Err("close_unsafe".into());
            }
        } else {
            let input = &payload[3][0];
            let args = json!([
                payload[2][0],
                input[0],
                input[1],
                payload[4][0][1],
                [
                    hex::encode(original),
                    hex::encode(first),
                    hex::encode(second)
                ]
            ]);
            let result =
                Agent::preview_task(&json!("replay_fence"), &args).map_err(|_| "close_fence")?;
            if result[0]
                != json!({"payment":"unknown","read":null,"retry":false,"dispatch":false,
                "divergence":attestation[1]})
            {
                return Err("close_unsafe".into());
            }
        }
        offsets.push(attestation[1].clone());
    }
    Ok(Value::Array(offsets))
}

pub(super) fn run(bin: &Path, candidate: bool, payload: &Value) -> Result<()> {
    let [_, scenario, binding, reviews, events, controls] =
        payload.as_array().ok_or("input")?.as_slice()
    else {
        return Err("close_input".into());
    };
    let image = market::paid();
    let rev = hash(&image);
    let host = &binding[0];
    if *binding != json!([[hash(b""), "buyer"], rev])
        || !reviews.as_array().is_some_and(|a| a.len() == 8)
        || !events.as_array().is_some_and(|a| a.len() == 96)
        || !controls.as_array().is_some_and(|a| a.len() == 8)
    {
        return Err("close_binding".into());
    }
    let events_in = events.as_array().ok_or("close_events")?;
    let plan = if candidate {
        Some(ReadPlan::compile(binding, reviews, events).map_err(|_| "close_compile")?)
    } else {
        None
    };
    let (queries, mut slots) = if let Some(p) = &plan {
        (p.reads(binding).ok_or("close_host")?.to_vec(), Vec::new())
    } else {
        worker::individual(host, reviews.as_array().ok_or("close_reviews")?, events_in)?
    };
    let pages = worker::call(bin, &queries, &image, &binding[1])?;
    if let Some(p) = plan {
        let state = queries.iter().zip(&pages).collect::<Vec<_>>();
        slots = p.route(binding, &state).ok_or("close_layout")?.to_vec();
    }
    let mut owners = vec![None; queries.len()];
    for (event, slot) in events_in.iter().zip(&slots) {
        let idx = slot.ok_or("close_missing")?;
        let i = event[0].as_u64().filter(|v| *v < 8).ok_or("close_owner")? as usize;
        if owners[idx].replace(i).is_some_and(|v| v != i) {
            return Err("close_collision".into());
        }
    }
    let raw = marks(&pages, &slots)?;
    let first = snapshot(&image)?;
    let passes = if scenario == 5 || scenario == 4 {
        if worker::call(bin, &queries, &image, &binding[1])? != pages {
            return Err("close_reopen".into());
        }
        2
    } else {
        1
    };
    let second = snapshot(&image)?;
    let checked = replay_images(&image, &first, &second);
    if checked[0] != binding[1] || !checked[1].is_null() {
        return Err("close_drift".into());
    }
    let mut entries = Vec::new();
    for ((q, mut page), owner) in queries.iter().zip(pages).zip(&owners) {
        let i = owner.ok_or("close_owner")?;
        let input = &reviews[i];
        let c = &controls[i];
        let review = Review::compile(host, &input[0]).ok_or("close_ticket")?;
        let mut anchor = review
            .witness(&input[1], q, &rev, &page)
            .ok_or("close_witness")?;
        alter(&mut page, &mut anchor, &c[0])?;
        if matches!(c[0].as_u64(), Some(1..=6 | 8)) {
            anchor = review
                .witness(&input[1], q, &rev, &page)
                .ok_or("close_witness")?;
        }
        entries.push(Value::Array(vec![
            q.clone(),
            anchor,
            page,
            c[1].clone(),
            c[2].clone(),
        ]));
    }
    let mut rejected = Value::Null;
    let views = if candidate {
        let f = json!([73, binding, reviews, events, binding, checked, entries]);
        if scenario == 5 {
            rejected = quarantine(&image, &first, &second, payload, Some(&f))?;
        }
        let mut result = reconcile(&f).map_err(|_| "close_review")?;
        if result[0] != 73
            || result[1] != *binding
            || result[3] != json!(slots)
            || result[4] != json!({"authority":[],"dispatch":false,"retry":false})
        {
            return Err("close_result".into());
        }
        let Value::Array(out) = result[2].take() else {
            return Err("close_views".into());
        };
        out
    } else {
        if scenario == 5 {
            rejected = quarantine(&image, &first, &second, payload, None)?;
        }
        entries
            .iter()
            .zip(&owners)
            .map(|(e, owner)| scalar(host, &reviews[owner.ok_or("close_owner")?], e))
            .collect::<Result<Vec<_>>>()?
    };
    if views.len() != queries.len() {
        return Err("close_length".into());
    }
    let calls = serde_json::to_vec(&queries)?;
    println!(
        "{}",
        json!([
            [queries.len() * passes, calls.len() * passes, hash(&calls)],
            raw,
            marks(&views, &slots)?,
            rejected,
            peak()?
        ])
    );
    Ok(())
}
