fn bind_sequence(data: &[Value], groups: &mut [Trials]) -> R<()> {
    let Some(at) = data.iter().position(|g| g["batch"][2][3] == json!([25])) else {
        return Ok(());
    };
    let prior = data[..at]
        .iter()
        .position(|g| g["batch"][2][3] == json!([24]))
        .ok_or((31, at))?;
    let base = parse(order!("follow.cases"))?;
    let plan = parse(order!("sequence.cases"))?;
    let code = parse(order!("sequence"))?;
    if base["bench"] != plan["bench"]
        || code["base"]
            != json!([
                "received.follow.json",
                hex::encode(Sha256::digest(order!("follow").as_bytes()))
            ])
    {
        return Err((31, at));
    }
    let (before, after) = groups.split_at_mut(at);
    let reference = &before[prior];
    let current = &mut after[0];
    let metrics = |i: usize| &data[i]["batch"][4][0][4]["metrics"];
    for sample in &mut current.samples {
        let index = sample.index;
        let old = reference.samples.get(index).ok_or((31, index))?;
        let a = &metrics(prior)[index];
        let b = &metrics(at)[index];
        if !same_work(a, b) || old.orders != sample.orders || old.state != sample.state {
            return Err((31, index));
        }
        let edge = json!([
            25,
            index,
            "same_work",
            24,
            old.scope,
            a["size"][1],
            b["size"][1]
        ]);
        sample.trace.push(edge.clone());
        current.record["edges"]
            .as_array_mut()
            .ok_or((31, index))?
            .push(edge);
    }
    Ok(())
}

fn trials() -> R<&'static Vec<Trials>> {
    static DATA: OnceLock<R<Vec<Trials>>> = OnceLock::new();
    DATA.get_or_init(|| {
        let data = parse(include_str!("../confirmation.json"))?;
        let data = list(&data)?;
        let mut groups = data.iter().map(read).collect::<R<Vec<_>>>()?;
        let ids = groups
            .iter()
            .flat_map(|g| g.samples.iter().map(|s| (s.mode, s.index)));
        if groups.is_empty() || !ids.is_sorted_by(|a, b| a < b) {
            return Err((31, 0));
        }
        bind_sequence(data, &mut groups)?;
        Ok(groups)
    })
    .as_ref()
    .map_err(|e| *e)
}

pub(super) fn records() -> R<impl Iterator<Item = &'static Value>> {
    Ok(trials()?.iter().map(|t| &t.record))
}

pub(super) fn measured(key: &Value, out: &mut Vec<Value>) -> R<()> {
    for data in trials()? {
        for item in &data.samples {
            for row in &item.values {
                if row[0][0] == *key {
                    out.push(json!([
                        row,
                        "paired",
                        data.record["source"],
                        data.record["receipt"],
                        item.index
                    ]));
                }
            }
        }
    }
    Ok(())
}

pub(crate) fn choose(args: &[Value]) -> R<Vec<Value>> {
    let ids = keys()?;
    let (primary, which) = match args {
        [] => (&ids[0], None),
        [metric] => (metric, None),
        [metric, v, i] => (metric, Some((n(v)?, n(i)?))),
        _ => return Err((27, 0)),
    };
    let bit = ids.iter().position(|k| k == primary).ok_or((27, 1))?;
    let mut rows = vec![];
    for data in trials()? {
        for s in &data.samples {
            if which.is_some_and(|k| k != (s.mode, s.index as u64)) {
                continue;
            }
            let selected = if s.chosen & (1 << bit) != 0 {
                s.mode
            } else {
                0
            };
            let mut veto = s.veto.clone();
            if (s.fragile & (1 << bit) != 0 || (*primary == 521 && !s.resolved))
                && !veto.contains(&n(primary)?)
            {
                veto.push(n(primary)?);
            }
            rows.push(json!([
                s.mode, s.index, s.orders, s.state, selected, veto, s.reached
            ]));
            if which.is_some() {
                rows.push(json!([
                    "scope",
                    s.scope,
                    s.reply,
                    data.record["source"],
                    data.program
                ]));
                for (i, v) in s.values.iter().enumerate() {
                    rows.push(json!([
                        ids[i],
                        v[1],
                        s.chosen & (1 << i) != 0,
                        s.reached & (1 << i) != 0
                    ]));
                }
                if !s.resolved {
                    rows.push(json!(["unresolved", 521, "launch_peak"]));
                }
                rows.extend_from_slice(&s.trace);
            }
        }
    }
    if rows.is_empty() {
        return Err((36, 0));
    }
    Ok(rows)
}

pub(super) fn approval(args: &[Value]) -> R<Vec<Value>> {
    static SAVED: OnceLock<Value> = OnceLock::new();
    let saved = SAVED.get_or_init(|| parse(include_str!("../approved.json")).unwrap());
    let (key, raw, source) = match args {
        [key] => (
            key,
            &saved["record"],
            json!(["archive", saved["source"], saved["artifact"], saved["host"]]),
        ),
        [key, v] => (key, v, json!(["input", hash(v)])),
        _ => return Err((27, 0)),
    };
    let index = keys()?.iter().position(|k| k == key).ok_or((27, 0))?;
    let expected = &saved["record"];
    let spec = parse(order!("approved.cases"))?;
    let c = &raw["confirmation"];
    let [m] = list(&c["metrics"])? else {
        return Err((31, 0));
    };
    let mut checks = spec["expected"].clone();
    checks["revisions"] = spec["pins"].clone();
    checks["totals"] = spec["totals"].clone();
    let [wtn, zyme] = list(&raw["loaded"])? else {
        return Err((31, 0));
    };
    if raw["v"] != 26
        || raw["approval"] != 2
        || raw["source"] != spec["source"]
        || raw["base"] != spec["base"]
        || raw["scope"] != "temporary"
        || raw["external_evidence"] != 0
        || !pin(wtn, 64)
        || !pin(zyme, 64)
        || c["checks"] != checks
        || c["policy"] != hex::encode(Sha256::digest(order!("approved").as_bytes()))
        || c["cases"] != hex::encode(Sha256::digest(order!("approved.cases").as_bytes()))
        || !pin(&c["session"], 64)
        || !pin(&c["series"], 64)
        || (c["session"] == expected["confirmation"]["session"]
            && c["link"] != expected["confirmation"]["link"])
        || c["link"]
            != hash(&json!([
                c["session"],
                c["series"],
                m["pair"],
                m["size"],
                m["raw"],
                m["full"]
            ]))
        || m["size"] != spec["bytes"][0]
        || m["full"] != spec["bytes"][1]
        || m["pair"][3] != spec["pins"][2]
    {
        return Err((31, 1));
    }
    let [t0, t1] = list(&m["ns"])? else {
        return Err((31, 2));
    };
    let [r0, r1] = list(&m["rss"])? else {
        return Err((31, 2));
    };
    let [calls, frames, request, wire, _] = list(&m["size"])? else {
        return Err((31, 2));
    };
    let inputs = [t0, t1, r0, r1, calls, frames, request, wire]
        .map(positive)
        .into_iter()
        .collect::<R<Vec<_>>>()?;
    let (mut trace, fragile) = trace(m, &clock()?)?;
    let resolved = resolved_peak(m, &mut trace)?;
    if m.get("idle").is_none() {
        return Err((31, 3));
    }
    let plan = job()?;
    let product = Bank::default().product(&plan)?;
    let mut kernel = product.plan.kernel()?;
    let [selected, met] = *kernel.apply(&inputs)? else {
        return Err((31, 4));
    };
    let accepted = if resolved { 15 } else { 13 };
    let achieved = met & accepted;
    let flags = (0..4).map(|i| achieved & (1 << i) != 0).collect::<Vec<_>>();
    if m["met"] != json!(flags) {
        return Err((31, 5));
    }
    let win = selected & accepted & !fragile;
    let context = hash(&json!([
        raw["source"],
        raw["base"],
        raw["loaded"],
        c["link"],
        c["cases"],
        source,
        clock()?
    ]));
    let metrics = keys()?
        .iter()
        .enumerate()
        .map(|(i, id)| {
            json!([
                [id, 26, context],
                [inputs[2 * i], inputs[2 * i + 1]],
                flags[i],
                win & (1 << i) != 0
            ])
        })
        .collect::<Vec<_>>();
    let route = if win & (1 << index) != 0 { 26 } else { 0 };
    let mut out = vec![
        json!([26, key, route, win, achieved, resolved, fragile]),
        json!(["scope", context, c["link"], hash(&plan), false]),
        source,
    ];
    out.extend(metrics);
    out.append(&mut trace);
    Ok(out)
}
