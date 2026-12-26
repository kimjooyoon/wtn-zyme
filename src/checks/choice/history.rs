fn read(raw: &Value) -> R<Trials> {
    let b = &raw["batch"];
    let s = &raw["source"];
    let zip = &raw["artifact"];
    let host = &raw["host"];
    let p = &raw["phase"];
    let conf = parse(order!("confirm.cases"))?;
    let span = parse(order!("span.cases"))?;
    let direct = parse(order!("direct"))?;
    let cases = parse(order!("cases"))?;
    let refs = json!([cases["reference"], direct["source"], conf["source"]]);
    let machine = &b[4][0][3];
    let sequence = b[2][3] == json!([25]);
    let session = sequence || b[2][3] == json!([24]);
    let specs = if sequence {
        vec![(parse(order!("sequence.cases"))?, order!("sequence"))]
    } else if session {
        vec![(parse(order!("follow.cases"))?, order!("follow"))]
    } else {
        vec![(conf.clone(), order!("confirm")), (span, order!("span"))]
    };
    let group: Vec<_> = specs.iter().map(|(spec, _)| &spec["v"]).collect();
    let links: Vec<_> = group
        .iter()
        .enumerate()
        .rev()
        .map(|(i, v)| json!([i + 1, [v]]))
        .collect();
    if raw["v"] != 1
        || !pin(&s[0], 40)
        || n(&s[1])? == 0
        || n(&s[2])? == 0
        || n(&zip[0])? == 0
        || zip[2] != format!("z5-confirm-{}", s[2])
        || !zip[1]
            .as_str()
            .and_then(|x| x.strip_prefix("sha256:"))
            .is_some_and(|x| pin(&json!(x), 64))
        || host[1] != "aarch64-unknown-linux-gnu"
        || list(host)?.len() != 7
        || p[0] != 1281
        || p[1] != "confirm"
        || p[2] != 0
        || n(&p[3])? == 0
        || n(&p[4])? == 0
        || b[0] != 62
        || b[1] != hash(&b[2])
        || b[2][0] != 3
        || b[2][1] != s[0]
        || list(&b[2][2])?.len() != 1
        || !pin(&b[2][2][0], 64)
        || b[2][3] != json!(group)
        || b[2][4] != json!(links)
        || b[3] != "passed"
        || list(&b[4])?.len() != specs.len()
        || list(machine)?.len() != 4
        || list(machine)?.iter().any(|x| !pin(x, 64))
    {
        return Err((31, 0));
    }
    let src = job()?;
    let product = Bank::default().product(&src)?;
    let mut kernel = product.plan.kernel()?;
    let mut samples = vec![];
    let mut edges = vec![];
    let num = positive(&parse(order!("purchase.cases"))?["terms"][0])?;
    for (offset, (spec, code)) in specs.iter().enumerate() {
        let link = &b[4][offset];
        let mode = n(&spec["v"])?;
        let e = &link[4];
        let body =
            json!({"v":mode,"external_evidence":0,"source":refs,"loaded":machine,"confirmation":e});
        if link[0] != mode
            || link[1] != hash(&body)
            || link[2] != refs
            || link[3] != *machine
            || e["source"] != conf["source"]
            || e["checks"] != spec["expected"]
            || e["policy"] != hex::encode(Sha256::digest(code.as_bytes()))
            || list(&e["metrics"])?.len() != list(&spec["bench"])?.len()
        {
            return Err((31, offset));
        }
        edges.push(json!([mode, "verified_at", link[1]]));
        if session {
            let pairs: Vec<_> = list(&e["metrics"])?
                .iter()
                .map(|m| json!([m["pair"], m["size"]]))
                .collect();
            if hash(&json!(pairs)) != e["checks"]["series"] {
                return Err((31, offset));
            }
        }
        for (index, m) in list(&e["metrics"])?.iter().enumerate() {
            let label = &spec["bench"][index];
            let (orders, state, count) = match mode {
                22 => (num, label.clone(), 1),
                23 => (positive(&label[0])?, label[1].clone(), 1),
                24 | 25 => {
                    let action = match n(&label[2])? {
                        0 => "poll",
                        1 => "reread",
                        _ => return Err((31, index)),
                    };
                    (positive(&label[0])?, json!(action), positive(&label[1])?)
                }
                _ => return Err((31, offset)),
            };
            let [calls, frames, rpc, frame, reply] = list(&m["size"])? else {
                return Err((31, index));
            };
            let [t0, t1] = list(&m["ns"])? else {
                return Err((31, index));
            };
            let [r0, r1] = list(&m["rss"])? else {
                return Err((31, index));
            };
            let inputs = [t0, t1, r0, r1, calls, frames, rpc, frame].map(positive);
            let args = inputs.into_iter().collect::<R<Vec<_>>>()?;
            let [chosen, reached] = *kernel.apply(&args)? else {
                return Err((27, index));
            };
            let (mut trace, fragile) = if session {
                if !spec["raw"].is_null() && m["raw"] != spec["raw"][index] {
                    return Err((31, index));
                }
                trace(m, &cases["clock"])?
            } else {
                (vec![json!(["median_only", 520, 521])], 0)
            };
            let resolved = resolved_peak(m, &mut trace)?;
            let accepted = if resolved { 15 } else { 13 };
            let reported = if m.get("idle").is_some() {
                reached & accepted
            } else {
                reached
            };
            let flags = (0..4).map(|i| reported & (1 << i) != 0).collect::<Vec<_>>();
            let expected_frames = if sequence { 1 } else { count };
            if m["met"] != json!(flags) || *frames != expected_frames {
                return Err((31, index));
            }
            let scope = hash(&json!([
                refs,
                host,
                cases["clock"],
                e["checks"]["sha256"],
                e["policy"],
                mode,
                index,
                orders,
                state,
                count,
                m["pair"]
            ]));
            let mut veto = vec![];
            let mut values = vec![];
            for (key, pair) in keys()?.iter().zip(args.as_chunks::<2>().0) {
                if pair[1] > pair[0] {
                    veto.push(n(key)?);
                }
                values.push(json!([[key, mode, scope], pair]));
            }
            samples.push(Sample {
                mode,
                index,
                orders,
                state,
                chosen: chosen & accepted & !fragile,
                fragile,
                sequence: if sequence {
                    Some(purchase::Evidence::read(m, label, &refs[2])?)
                } else {
                    None
                },
                reached: reached & accepted,
                resolved,
                veto,
                values,
                reply: positive(reply)?,
                scope,
                trace,
            });
        }
    }
    let record = json!({"source":s,"artifact":zip,"host":host,"receipt":b[1],"producer":[refs,machine],
        "group":b[2][3],"links":b[2][4],"coverage":"unpaired","edges":edges,
        "observed":[[[504,1281,b[1]],p[3]],[[505,1281,b[1]],p[4]]]});
    Ok(Trials {
        samples,
        program: hash(&src),
        record,
    })
}
