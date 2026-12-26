impl Index {
    fn consume(&mut self, report: &Value, data: &Value) -> R<()> {
        for c in table("consumers").iter().filter(|c| c[2] == *report) {
            let mut t = data;
            for k in array(&c[5], 0)? {
                t = if let Some(key) = k.as_str() {
                    &t[key]
                } else {
                    &t[k.as_u64().unwrap() as usize]
                };
            }
            self.uses
                .insert(id(c), t.as_u64().ok_or((27, id(c) as usize))?);
        }
        for link in table("links").iter().filter(|l| l[2] == *report) {
            let Some(observation) = data.get(key(link, 3)) else {
                continue;
            };
            let rows = array(&observation["checked"], 0)?;
            let queries = observation["queries"].as_u64().ok_or((27, 0))?;
            let rejected = observation["rejected_pins"].as_u64().ok_or((27, 0))?;
            if observation["v"] != 1
                || !(2..=256).contains(&rows.len())
                || queries < rows.len() as u64
                || rejected == 0
            {
                return Err((31, 0));
            }
            let mut ok = 0;
            let mut prior = &Value::Null;
            let mut seen = BTreeSet::new();
            for (i, row) in rows.iter().enumerate() {
                let [src, reply, n, success, receipt, state] = array(row, i)? else {
                    return Err((27, i));
                };
                if ![src, reply, receipt, state].iter().all(|v| hex_id(v, 64))
                    || !n.as_u64().is_some_and(|n| (1..=4096).contains(&n))
                    || !seen.insert((src.as_str(), reply.as_str(), prior.as_str()))
                {
                    return Err((31, i));
                }
                match success.as_bool() {
                    Some(true) if prior != state => ok += 1,
                    Some(false) if state == prior => (),
                    _ => return Err((31, i)),
                }
                prior = state;
            }
            if ok == 0 || ok == rows.len() {
                return Err((31, 0));
            }
            let to = link[1].as_u64().unwrap() as u16;
            self.links.insert(
                (id(link), to),
                json!([link[0], to, ok, rows.len() - ok, rejected, queries]),
            );
        }
        for src in table("sources").iter().filter(|s| s[0] == *report) {
            if !src[1]
                .as_object()
                .unwrap()
                .iter()
                .all(|(k, v)| data[k] == *v)
            {
                return Err((31, 0));
            }
            let trials = array(&data["trials"], 1)?;
            if !(1..=256).contains(&trials.len()) {
                return Err((27, 1));
            }
            for (i, t) in trials.iter().enumerate() {
                let n = t["n"].as_u64().filter(|n| *n > 0).ok_or((27, i))?;
                if !hex_id(&t["pin"], 64)
                    || !hex_id(&t["payload"][1], 64)
                    || !hex_id(&t["ledger"][1], 64)
                    || !hex_id(&t["ledger"][2], 64)
                {
                    return Err((31, i));
                }
                for b in table("bindings").iter().filter(|b| b[3] == *report) {
                    let fields = array(&t[key(b, 4)], i)?;
                    let mut row = vec![];
                    for slot in table("slots") {
                        let k = slot[1].as_u64().unwrap() as usize;
                        if let Some(v) = fields.get(k) {
                            row.push(pair(slot, v)?);
                        } else if k < 3 {
                            return Err((27, i));
                        }
                    }
                    if self.values.insert((id(b), n), row).is_some() {
                        return Err((27, i));
                    }
                }
            }
        }
        Ok(())
    }
}

pub(in super::super) fn project(args: &[Value]) -> R<(Value, Option<Box<Index>>)> {
    let schema = hash(spec());
    if args.is_empty() {
        return Ok((json!([60, schema, reports()]), None));
    }
    if let [op, rev, rows] = args
        && op == "ordered_reuse"
    {
        return Ok((json!([60, ordered(rev, rows)?]), None));
    }
    let [meta, inputs] = args else {
        return Err((27, 0));
    };
    let [rev, bin, cpu, run, job] = array(meta, 1)? else {
        return Err((27, 1));
    };
    let label = |v: &Value| {
        v.as_str().is_some_and(|s| {
            !s.is_empty() && s.len() <= 96 && s.bytes().all(|c| c.is_ascii_graphic())
        })
    };
    if !hex_id(rev, 40)
        || !hex_id(bin, 64)
        || array(cpu, 1)?.len() != 7
        || cpu[0] != 1
        || !(1..=4).all(|i| {
            cpu[i].as_str().is_some_and(|s| {
                !s.is_empty()
                    && s.len() <= 128
                    && s.bytes().all(|c| c == 32 || c.is_ascii_graphic())
            })
        })
        || !(5..=6).all(|i| cpu[i].as_u64().is_some_and(|n| n > 0))
        || !label(run)
        || !label(job)
    {
        return Err((27, 1));
    }
    let mut allowed = reports();
    let mut idx = Box::<Index>::default();
    let mut pins = vec![];
    let inputs = array(inputs, 2)?;
    if inputs.is_empty() || inputs.len() > allowed.len() {
        return Err((27, 2));
    }
    for (i, input) in inputs.iter().enumerate() {
        let [rid, data] = array(input, i)? else {
            return Err((27, i));
        };
        if !allowed.remove(&rid.as_u64().ok_or((27, i))?) {
            return Err((27, i));
        }
        idx.consume(rid, data)?;
        pins.push(json!([rid, hash(data)]));
    }
    let mut body = vec![json!(schema), meta.clone(), json!(pins)];
    idx.source = body.clone();
    body.push(json!(
        idx.values
            .iter()
            .map(|((k, n), row)| json!([k, n, row]))
            .collect::<Vec<_>>()
    ));
    body.push(json!(
        idx.uses
            .iter()
            .map(|(k, v)| [u64::from(*k), *v])
            .collect::<Vec<_>>()
    ));
    body.push(json!(idx.links.values().collect::<Vec<_>>()));
    let body = Value::Array(body);
    let digest = hash(&body);
    idx.source.insert(0, json!(digest));
    Ok((json!([60, digest, body]), Some(idx)))
}
