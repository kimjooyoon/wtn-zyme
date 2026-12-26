fn recovery(saved: Option<&Value>, args: &[Value]) -> R<Value> {
    let [metric, approval, opening] = args else {
        return Err((27, 0));
    };
    let rows = crate::checks::purchase::lower(args)?;
    let digest = hash(&json!(["zyme.read", 1, metric, approval, opening, rows]));
    let ticket = json!(["read", 1, metric, digest]);
    let Some(saved) = saved else {
        return Ok(ticket);
    };
    if saved != &ticket {
        return Err((31, 0));
    }
    match rows.as_slice() {
        [choice, scope, expect, frame]
            if choice[0] == 25
                && choice[1] == 25
                && scope[0] == "scope"
                && expect[0] == "expect"
                && frame[0] == "frame"
                && frame[1] == json!([3, approval[1], 3]) =>
        {
            Ok(json!(["inspect", scope, expect, frame]))
        }
        [choice, scope, retain]
            if choice[0] == 0
                && scope[0] == "scope"
                && retain[0] == "retain"
                && retain[1][0] == 62
                && retain[1][1] == 6 =>
        {
            Ok(json!(["retain", scope, retain[1]]))
        }
        _ => Err((36, 0)),
    }
}

fn transfer(saved: &Value, row: &Value) -> Option<u8> {
    let name = |v: &Value| {
        v.as_str().is_some_and(|s| {
            (1..=100).contains(&s.len()) && crate::target::name(s.as_bytes(), false)
        })
    };
    let receipt = |v: &Value| {
        v.as_str()
            .and_then(|s| s.strip_prefix("demand-"))
            .is_some_and(|s| {
                s.len() == 64
                    && s.bytes()
                        .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
            })
    };
    if saved.as_object()?.len() != 5
        || !receipt(&saved["claim"])
        || saved["phase"] != "given"
        || saved["payer"] == saved["by"]
        || !(2..=1_000_000_000).contains(&saved["amount"].as_u64()?)
        || !name(&saved["payer"])
        || !name(&saved["by"])
        || row.get("error").is_some()
        || row.get("isError").is_some()
        || !name(&row["claim"])
        || !name(&row["phase"])
        || !name(&row["payer"])
        || !name(&row["by"])
        || !row["amount"].is_u64()
    {
        return None;
    }
    let mut mask = 0;
    for (i, k) in ["claim", "phase", "payer", "by", "amount"]
        .iter()
        .enumerate()
    {
        mask |= u8::from(saved[*k] != row[*k]) << i;
    }
    Some(mask)
}

fn recover_reward(same_market: &Value, saved: &Value, observed: &Value) -> R<Value> {
    let trusted = same_market == true;
    let terms = if let Some(batch) = saved.as_array() {
        if !(1..=256).contains(&batch.len()) {
            return Err((4, 1));
        }
        let page = observed["items"].as_array().filter(|items| {
            trusted
                && observed.get("error").is_none()
                && observed.get("isError").is_none()
                && pin(&observed["revision"], &[64])
                && observed["next_index"].is_null()
                && items.len() == batch.len()
        });
        batch
            .iter()
            .enumerate()
            .map(|(i, expected)| page.and_then(|items| transfer(expected, &items[i])))
            .collect()
    } else {
        vec![if trusted {
            transfer(saved, observed)
        } else {
            None
        }]
    };
    Ok(json!({"terms":terms,"attribution":null,"retry":false,"dispatch":false}))
}

#[derive(Default)]
struct Custody {
    stop: Vec<usize>,
    review: Vec<usize>,
    hold: Vec<usize>,
}

fn custody(files: &[Value], observed: &Value) -> Option<Custody> {
    let (summary, rows) = observed.as_array()?.split_last()?;
    let n = files.len();
    let meter = &summary["intake"];
    let runs = meter["runs"].as_u64()?;
    let input = meter["input_bytes"].as_u64()?;
    let stored = meter["stored_bytes"].as_u64()?;
    let route = meter["route_bytes"].as_u64()?;
    let count = n as u64;
    if rows.len() != n
        || summary.as_object()?.len() != 3
        || summary["files"] != n
        || summary["refused"] != n
        || meter.as_object()?.len() != 7
        || meter["v"] != 1
        || meter["created"] != 0
        || meter["judged"] != n
        || !(1..=count).contains(&runs)
        || !(count..=count << 23).contains(&input)
        || stored > runs << 23
        || (n == 1 && route != 0)
        || (n > 1 && !(count..=input.min(count * 1024)).contains(&route))
    {
        return None;
    }
    let mut seen = std::collections::BTreeSet::new();
    let mut actions = Custody::default();
    for (i, (expected, row)) in files.iter().zip(rows).enumerate() {
        let key = expected.as_str()?;
        let conflict = &row["collision"];
        if !(1..=4096).contains(&key.len())
            || !seen.insert(key)
            || row.as_object()?.len() != 5
            || row["file"] != *expected
            || row["refused"] != "name_taken"
            || !row["because"].is_string()
            || conflict.as_object()?.len() != 3
            || conflict["v"] != 1
            || conflict["source"] != "stored"
        {
            return None;
        }
        match (conflict["bytes"].as_str()?, row["next"].as_str()?) {
            ("same", "stop") if stored != 0 => actions.stop.push(i),
            ("different", "review") => actions.review.push(i),
            ("unknown", "hold") => actions.hold.push(i),
            _ => return None,
        }
    }
    if (runs == 1 && !actions.hold.is_empty())
        || (actions.stop.len() == n
            && (stored > input
                || (runs == count && stored != input)
                || (runs == 1 && stored * count != input)))
    {
        return None;
    }
    Some(actions)
}

fn recover_intake(bound: &Value, files: &Value, reply: &Value) -> R<Value> {
    let keys = array(files, 1)?;
    if !(1..=64).contains(&keys.len()) {
        return Err((4, 1));
    }
    let Custody { stop, review, hold } = (bound == true)
        .then(|| custody(keys, reply))
        .flatten()
        .unwrap_or_else(|| Custody {
            hold: (0..keys.len()).collect(),
            ..Custody::default()
        });
    Ok(
        json!({"stop":stop,"review":review,"hold":hold,"dispatch":false,"retry":false,"adoption":null}),
    )
}
