use super::*;

pub(super) fn prefix(items: &Value, cap: usize) -> Result<Value> {
    let all = items.as_array().ok_or("access_items")?;
    for count in (1..=all.len()).rev() {
        let slice = &all[..count];
        let bytes = serde_json::to_vec(slice)?.len();
        if bytes <= cap {
            return Ok(
                json!({"items":slice,"bytes":bytes,"count":count,"next_index":(count<all.len()).then_some(count)}),
            );
        }
        if count == 1 {
            return Ok(json!({"hold":"oversize_head","required":bytes}));
        }
    }
    Err("access_empty".into())
}

pub(super) fn fallback(jobs: &mut Vec<Value>, o: &Observation) {
    let visible = shown(&o.last, 1);
    let first = if visible {
        json!({"hex":"ff"})
    } else {
        Value::Null
    }
    .to_string()
    .len();
    for cap in [first + 1, first + 2] {
        let want = if !visible {
            json!({"hold":"withheld"})
        } else if first + 2 <= cap {
            json!(["page", first + 2])
        } else if o.single <= cap {
            json!(["read", o.single])
        } else {
            json!({"hold":"oversize_head"})
        };
        add(
            jobs,
            "page_fallback",
            json!([visible, first, cap, 1, [["read", 1, o.single]]]),
            want,
        );
    }
}

pub(super) fn project(jobs: &mut Vec<Value>, at: [usize; 4], items: &Value) -> Result<()> {
    let mut rows = vec![];
    let mut visible = vec![];
    let mut mask = vec![];
    let mut slots: Vec<Value> = vec![];
    let mut reads: Vec<Value> = vec![];
    let mut cached = vec![];
    let mut cache = vec![];
    let mut ranges: Vec<[usize; 2]> = vec![];
    let mut expanded = vec![];
    let mut literals = 0;
    let anchors = [0, 1, 2, 3].map(|i| slot(items, i));
    for (i, k) in anchors.into_iter().enumerate() {
        let name = ["own", "n.t", "n.t", "c"][i];
        let (offset, raw) = match k {
            None => (90 + IDS[i], "00"),
            Some(_) if i == 3 => (2, "78"),
            _ => (1, "ff"),
        };
        let shown = k.is_some();
        rows.push(json!([name, offset, raw, shown]));
        visible.push(json!([name, shown.then_some((offset, raw))]));
        expanded.push(shown.then_some(raw));
        mask.push(shown.then_some(name));
        cached.push(k.map(|x| json!(["cache", x])));
        match k {
            None => {
                slots.push(Value::Null);
                reads.push(Value::Null);
            }
            Some(j) if j < i => {
                slots.push(slots[j].clone());
                reads.push(reads[j].clone());
            }
            Some(j) if j == i => {
                slots.push(json!(literals));
                literals += 1;
                cache.push(json!([i, at, name, offset, raw]));
                if let Some(last) = ranges.last_mut().filter(|r| r[1] == i) {
                    last[1] = i + 1;
                } else {
                    ranges.push([i, i + 1]);
                }
                let r = ranges.len() - 1;
                reads.push(json!(["read", r, i - ranges[r][0]]));
            }
            _ => return Err("access_anchor".into()),
        }
    }
    let mode = json!(["original", false]);
    let costs = [0, 1, 2, 3].map(|i| items[i].to_string().len());
    let bytes = items.to_string().len();
    let basic = json!([at, rows]);
    add(
        jobs,
        "page_slots",
        basic.clone(),
        json!([at[3], literals, slots]),
    );
    add(jobs, "page_mask", basic, json!(mask));
    add(
        jobs,
        "page_anchors",
        json!([at, rows, true]),
        json!(anchors),
    );
    add(
        jobs,
        "page_costs",
        json!([at, rows, mode]),
        json!([costs, bytes]),
    );
    add(
        jobs,
        "page_mode",
        json!([at, rows, "original"]),
        json!([false, bytes, 0]),
    );
    for cap in [costs[0] + 1, costs[0] + 2, bytes - 1, bytes] {
        add(
            jobs,
            "page_prefix",
            json!([at, rows, mode, null, cap]),
            prefix(items, cap)?,
        );
    }
    let token = hash(&serde_json::to_vec(&json!([
        "delivery_index/1",
        at,
        true,
        false,
        1,
        visible
    ]))?);
    add(
        jobs,
        "page_suffix",
        json!([at, rows, mode, null, costs[0] + 2, 1]),
        json!([1, token]),
    );
    add(
        jobs,
        "page_ranges",
        json!([at, rows, mode, null, []]),
        json!({"ranges":ranges,"slots":reads}),
    );
    add(
        jobs,
        "page_ranges",
        json!([at, rows, mode, null, cache]),
        json!({"ranges":[],"slots":cached}),
    );
    add(
        jobs,
        "page_expand",
        json!([at, rows, mode, null, items]),
        json!(expanded),
    );
    jobs.push(json!({"op":"page_expand","args":[at,rows,mode,null,[1]],"want":null}));
    Ok(())
}
