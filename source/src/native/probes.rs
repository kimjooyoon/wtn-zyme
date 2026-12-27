use crate::{Result, Value, json};

fn array(v: &Value) -> Result<&[Value]> {
    v.as_array()
        .map(Vec::as_slice)
        .ok_or_else(|| "probe_array".into())
}

fn number(v: &Value) -> Result<usize> {
    v.as_u64()
        .and_then(|n| usize::try_from(n).ok())
        .ok_or_else(|| "probe_number".into())
}

fn due(gate: &Value) -> Result<&[Value]> {
    let ids = array(&gate["domains_due"])?;
    if ids.len() > 10 {
        return Err("probe_domains".into());
    }
    for (i, id) in ids.iter().enumerate() {
        let n = number(id)?;
        if !(10..=100).contains(&n) || !n.is_multiple_of(10) || ids[..i].contains(id) {
            return Err("probe_domain".into());
        }
    }
    Ok(ids)
}

pub(super) fn queries(gate: &Value, attached: bool) -> Result<Vec<Value>> {
    if !attached {
        return Ok(vec![
            json!(["milestones"]),
            json!(["goals"]),
            json!(["choose", "resume", 512]),
            json!(["probe", "wtn-zyme#feedback_resume"]),
            json!(["next"]),
            json!(["outcomes", "resume"]),
            json!(["checkpoint", 10]),
            json!(["find", {"term":["receipt","scope"],"reference":"wtn#reconcile"}]),
        ]);
    }
    let mut requests = vec![
        json!(["counts"]),
        json!(["milestones"]),
        json!(["checkpoint"]),
        json!(["next"]),
        json!(["batch"]),
        json!(["batch", "items"]),
        json!(["batch", "missing"]),
    ];
    requests.extend(due(gate)?.iter().map(|id| json!(["stage", id, 4096])));
    Ok(requests)
}

struct Page<'a> {
    total: usize,
    rows: &'a [Value],
}

fn page(reply: &Value) -> Result<Page<'_>> {
    let [stamp, count, cursor, data] = array(reply)? else {
        return Err("probe_page".into());
    };
    let stamp = stamp
        .as_str()
        .filter(|s| !s.is_empty())
        .ok_or("probe_stamp")?;
    let total = number(count)?;
    let rows = array(data)?;
    let valid = if rows.len() == total {
        cursor.is_null()
    } else {
        !rows.is_empty() && rows.len() < total && cursor == &json!([stamp, rows.len()])
    };
    if !valid {
        return Err("probe_cursor".into());
    }
    Ok(Page { total, rows })
}

impl Page<'_> {
    fn first(&self) -> Result<&Value> {
        self.rows.first().ok_or_else(|| "probe_empty".into())
    }
}

fn initial(plan: &Value, pages: &[Page<'_>]) -> Result<()> {
    let [
        milestones,
        goals,
        choose,
        probe,
        next,
        outcomes,
        checkpoint,
        find,
    ] = pages
    else {
        return Err("probe_initial_count".into());
    };
    let targets = number(&plan["counts"]["targets"])?;
    if milestones.first()?["targets"] != targets
        || goals.total == 0
        || choose.first()?["goal"] != "resume"
        || probe.first()? != &json!({"accepted":true,"synthetic":true,"promote":false})
        || next.total == 0
        || outcomes.total == 0
        || checkpoint.total != targets.div_ceil(10)
        || find.total == 0
    {
        return Err("probe_initial".into());
    }
    Ok(())
}

fn attached_pages(plan: &Value, gate: &Value, pages: &[Page<'_>]) -> Result<()> {
    let [counts, milestones, checkpoint, next, batch, items, missing] = pages else {
        return Err("probe_attached_count".into());
    };
    let n = counts.first()?;
    let states = json!({
        "planned":number(&n["planned"])?,
        "in_progress":number(&n["in_progress"])?,
        "done":number(&n["done"])?,
    });
    let m = milestones.first()?.as_object().ok_or("probe_milestones")?;
    if batch.first()? != &gate["batch"]
        || items.total != number(&gate["batch"]["size"])?
        || missing.total != number(&gate["batch"]["missing"])?
        || gate["states"] != states
        || m.is_empty()
        || m.iter().any(|(key, value)| gate.get(key) != Some(value))
    {
        return Err("probe_attached".into());
    }
    if gate.get("next").ok_or("probe_next")?.is_null() {
        if checkpoint.total != 0 || next.total != 0 {
            return Err("probe_complete".into());
        }
        return Ok(());
    }
    let [a, b] = array(&gate["window"]["ranks"])? else {
        return Err("probe_ranks".into());
    };
    let start = number(a)?.checked_sub(1).ok_or("probe_start")?;
    let window = array(&plan["sequence"])?
        .get(start..number(b)?)
        .filter(|ids| !ids.is_empty())
        .ok_or("probe_window")?;
    let id = &next.first()?[1];
    if checkpoint.total != window.len()
        || checkpoint.first()?[0] != window[0]
        || !id.is_string()
        || !window.contains(id)
    {
        return Err("probe_checkpoint".into());
    }
    Ok(())
}

fn summary(plan: &Value, id: &Value, page: &Page<'_>) -> Result<Value> {
    let stage = array(&plan["stages"])?
        .iter()
        .find(|s| &s["id"] == id)
        .ok_or("probe_stage")?;
    let (header, body) = page.rows.split_first().ok_or("probe_header")?;
    let (links, checks) = body.split_last_chunk::<10>().ok_or("probe_checks")?;
    if page.total != page.rows.len()
        || &header[0] != id
        || checks.as_slice() != array(&stage["checks"])?
    {
        return Err("probe_stage_rows".into());
    }
    let mut links = links.iter();
    for (field, kind) in [("features", "delivers"), ("requires", "depends")] {
        for key in array(&stage[field])? {
            if links.next() != Some(&json!([kind, key, true])) {
                return Err("probe_link".into());
            }
        }
    }
    if links.next().is_some() {
        return Err("probe_extra".into());
    }
    let feature = stage["feature"].as_str().ok_or("probe_feature")?;
    Ok(json!([id, feature, page.total]))
}

pub(super) fn verify(
    plan: &Value,
    gate: &Value,
    attached: bool,
    replies: &[Value],
) -> Result<Vec<Value>> {
    let ids = if attached { due(gate)? } else { &[] };
    let expected = if attached { 7 + ids.len() } else { 8 };
    if replies.len() != expected {
        return Err("probe_count".into());
    }
    let pages = replies.iter().map(page).collect::<Result<Vec<_>>>()?;
    if !attached {
        initial(plan, &pages)?;
        return Ok(vec![]);
    }
    let (base, stages) = pages.split_at(7);
    attached_pages(plan, gate, base)?;
    ids.iter()
        .zip(stages)
        .map(|(id, reply)| summary(plan, id, reply))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const STAMP: &str = "0123456789abcdef0123456789abcdef";

    fn one(row: Value) -> Value {
        json!([STAMP, 1, null, [row]])
    }

    fn two(first: Value) -> Value {
        json!([STAMP, 2, [STAMP, 1], [first]])
    }

    #[test]
    fn initial_rounds_up_and_rejects_bad_pages() {
        let plan = json!({"counts":{"targets":11}});
        let gate = json!({"domains_due":[10]});
        let requests = queries(&gate, false).unwrap();
        assert_eq!(requests.len(), 8);
        assert_eq!(requests[2], json!(["choose", "resume", 512]));
        assert_eq!(requests[6], json!(["checkpoint", 10]));
        let rows = vec![
            one(json!({"targets":11})),
            one(json!(["resume", [10, 1, 0]])),
            one(json!({"goal":"resume"})),
            one(json!({"accepted":true,"synthetic":true,"promote":false})),
            one(json!(["flow", "a", "verify", 10])),
            one(json!(["flow", "resume"])),
            two(json!(["a", "in_progress", "flow"])),
            one(json!(["b"])),
        ];
        assert!(verify(&plan, &gate, false, &rows).unwrap().is_empty());
        assert!(verify(&plan, &gate, false, &rows[..7]).is_err());
        for (i, bad) in [
            (0, json!([-1, 27])),
            (1, json!([STAMP, "1", null, []])),
            (2, one(json!({"goal":"other"}))),
            (
                3,
                one(json!({"accepted":true,"synthetic":true,"promote":true})),
            ),
            (4, json!([STAMP, 0, null, []])),
            (5, json!([STAMP, 1, null, {}])),
            (6, one(json!(["a"]))),
            (6, json!([STAMP, 2, ["other", 1], [["a"]]])),
            (7, json!([STAMP, 1, null, [], 0])),
        ] {
            let mut changed = rows.clone();
            changed[i] = bad;
            assert!(verify(&plan, &gate, false, &changed).is_err());
        }
    }

    fn active() -> (Value, Value, Vec<Value>) {
        let mut plan = json!({"sequence":["a","b","c","d"],"stages":[]});
        let gate = json!({
            "states":{"planned":1,"in_progress":1,"done":2},
            "next":20,"window":{"ranks":[2,3]},"domains_due":[10,30],
            "batch":{"size":2,"missing":1}
        });
        let mut replies = vec![
            one(gate["states"].clone()),
            one(json!({"next":20,"window":gate["window"]})),
            two(json!(["b", "planned", "flow"])),
            one(json!(["flow", "c", "verify", 20])),
            one(gate["batch"].clone()),
            two(json!([2, "b", "planned", null])),
            one(json!([2, "b", "planned", null])),
        ];
        for id in [10, 30] {
            let checks: Vec<_> = (0..10)
                .map(|i| json!([format!("m{i}"), "eq", 0, "n"]))
                .collect();
            plan["stages"].as_array_mut().unwrap().push(json!({
                "id":id,"feature":"f","features":["f"],"requires":["r"],"checks":checks
            }));
            let mut rows = vec![
                json!([id, format!("plan/{id}"), "method"]),
                json!(["delivers", "f", true]),
                json!(["depends", "r", true]),
            ];
            rows.extend(checks);
            replies.push(json!([STAMP, 13, null, rows]));
        }
        (plan, gate, replies)
    }

    #[test]
    fn active_window_and_ordered_stage_evidence() {
        let (plan, mut gate, rows) = active();
        let requests = queries(&gate, true).unwrap();
        assert_eq!(requests.len(), 9);
        assert_eq!(requests[6], json!(["batch", "missing"]));
        assert_eq!(requests[7], json!(["stage", 10, 4096]));
        assert_eq!(requests[8], json!(["stage", 30, 4096]));
        assert_eq!(
            verify(&plan, &gate, true, &rows).unwrap(),
            vec![json!([10, "f", 13]), json!([30, "f", 13])]
        );
        assert!(verify(&plan, &gate, true, &rows[..8]).is_err());
        let mut pending = rows.clone();
        pending[7][1] = json!(14);
        pending[7][2] = json!([STAMP, 13]);
        assert!(verify(&plan, &gate, true, &pending).is_err());
        for (i, bad) in [
            (0, one(json!({"planned":1,"in_progress":2,"done":1}))),
            (1, one(json!({"next":30}))),
            (2, two(json!(["c"]))),
            (3, one(json!(["flow", "a"]))),
            (3, one(json!(["flow", "d"]))),
            (4, one(json!({"size":1,"missing":1}))),
            (5, one(json!([2, "b"]))),
            (6, json!([STAMP, 0, null, []])),
            (7, rows[8].clone()),
            (8, two(json!([30]))),
        ] {
            let mut changed = rows.clone();
            changed[i] = bad;
            assert!(verify(&plan, &gate, true, &changed).is_err());
        }
        for (i, j, v) in [
            (1usize, 0usize, json!("depends")),
            (2, 2, json!(false)),
            (12, 2, json!(1)),
        ] {
            let mut changed = rows.clone();
            changed[8][3][i][j] = v;
            assert!(verify(&plan, &gate, true, &changed).is_err());
        }
        for ranks in [
            json!([0, 3]),
            json!([3, 2]),
            json!([2, 5]),
            json!([2, 3, 4]),
        ] {
            gate["window"]["ranks"] = ranks;
            assert!(verify(&plan, &gate, true, &rows).is_err());
        }
        for domains in [json!(null), json!([10, 10]), json!([15]), json!([110])] {
            gate["domains_due"] = domains;
            assert!(queries(&gate, true).is_err());
        }
    }

    #[test]
    fn no_checkpoint_or_next_after_completion() {
        let (plan, mut gate, mut rows) = active();
        gate["states"] = json!({"planned":0,"in_progress":0,"done":4});
        gate["batch"] = json!({"size":0,"missing":0});
        gate["next"] = Value::Null;
        gate["window"] = Value::Null;
        rows[0] = one(gate["states"].clone());
        rows[1] = one(json!({"next":null,"window":null}));
        rows[4] = one(gate["batch"].clone());
        for i in [2, 3, 5, 6] {
            rows[i] = json!([STAMP, 0, null, []]);
        }
        assert!(verify(&plan, &gate, true, &rows).is_ok());
        for i in [2, 3] {
            let mut changed = rows.clone();
            changed[i] = one(json!(["flow", "a"]));
            assert!(verify(&plan, &gate, true, &changed).is_err());
        }
    }
}
