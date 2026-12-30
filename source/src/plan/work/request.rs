use super::{BTreeMap, Graph, Value, checks, groups, hash, json, observe, pack, refill, speed};

pub(super) fn series(name: Option<&str>) -> bool {
    matches!(
        name,
        Some(
            "scale"
                | "restore"
                | "replay_cover"
                | "gather"
                | "scatter"
                | "fused"
                | "phase"
                | "phase_commit"
                | "event_commit"
                | "event_windows"
                | "event_program"
                | "event_matrix"
                | "event_snapshot"
                | "event_stage"
                | "event_session"
                | "session_split"
                | "stage_compile"
                | "event_resume"
                | "history_join"
                | "event_recovery"
                | "event_history"
                | "event_pick"
                | "push_range"
                | "claim_build"
                | "preview_group"
                | "preview_rows"
                | "preview_window"
                | "pair_storage"
                | "phase_layout"
                | "phase_pack"
                | "phase_wire"
                | "phase_reuse"
                | "phase_reduce"
                | "phase_sweep"
                | "phase_batch"
                | "phase_program"
                | "phase_ingest"
                | "phase_source"
                | "phase_cursor"
                | "phase_lowering"
                | "phase_minimize"
                | "phase_pipeline"
                | "phase_patch"
                | "phase_refresh"
                | "phase_matrix"
                | "phase_index"
                | "phase_ranges"
                | "phase_ranges_index"
                | "optimize"
                | "original"
                | "columns"
                | "resident"
                | "heap"
                | "restart"
                | "lookup",
        )
    )
}

pub(super) fn ledger(g: &Graph, key: &Value) -> Option<Vec<Value>> {
    if key == "claim_build" {
        return crate::report::claim::rows(g, None);
    }
    if key == "push_range" {
        return g.push_rows(None);
    }
    if key == "original" {
        let mut page = Vec::new();
        if let Some(rows) = g.ledger.as_ref().and_then(Value::as_array)
            && let Some(seal) = rows.iter().find(|r| r[0] == "scale" && r[1] == "original")
        {
            page.push(rows.first()?.clone());
            page.push(seal.clone());
            page.push(
                rows.iter()
                    .find(|r| r[0] == "scale" && r[1] == "build" && r[2] == "wtn.reference")?
                    .clone(),
            );
        } else {
            page.push(json!(["hold", "unmeasured", "original"]));
        }
        page.push(json!(["links", "wtn-zyme#original_build"]));
        page.push(json!(["work", "scale"]));
        return Some(page);
    }
    if key == "optimize" {
        return crate::native::duel::columns::optimize::query(g, &[]);
    }
    if let Some(op @ ("columns" | "resident" | "heap" | "restart" | "lookup")) = key.as_str() {
        return columns(g, op, None);
    }
    let base = key == "ledger";
    if let Some(pair) = &g.replica {
        if base {
            return pair.decisions("ledger", None);
        }
        let id = if key == "session_split" {
            "event_session"
        } else {
            key.as_str()?
        };
        if let Some(rows) = pair.decisions("ledger", Some(id)) {
            return Some(rows);
        }
    }
    if let Some(v) = &g.ledger {
        let rows = v.as_array()?;
        if base || rows.iter().any(|r| &r[0] == key) {
            let include = |r: &&Value| match r[0].as_str() {
                Some("source" | "pins") => true,
                key_name if series(key_name) => &r[0] == key,
                _ => base,
            };
            let mut out: Vec<_> = rows.iter().filter(include).cloned().collect();
            if let Some(pair) = &g.replica {
                pair.read_routes(&mut out)?;
                pair.batch_routes(&mut out)?;
            }
            return Some(out);
        }
    }
    Some(vec![json!([
        "hold",
        "unmeasured",
        key,
        g.repos.get("wtn-zyme")
    ])])
}

fn columns(g: &Graph, op: &str, id: Option<&str>) -> Option<Vec<Value>> {
    let mut out = Vec::new();
    if let Some(v) = &g.ledger {
        for r in v.as_array()? {
            if r[0] == op && r[1] == id.unwrap_or("summary") {
                let mut row = r.clone();
                if let Some(name) = id
                    && let Some(next) = g.paired.next(op, name)
                {
                    row[7]["pairs"] = next;
                }
                out.push(row);
            }
        }
    }
    if op == "lookup"
        && id.is_none()
        && !out.is_empty()
        && g.ledger
            .as_ref()
            .and_then(Value::as_array)
            .is_some_and(|rows| rows.iter().any(|r| r[0] == "scale" && r[1] == "index"))
    {
        out[0][2]["index"] = json!(["work", ["lookup", "index"]]);
    }
    if out.is_empty() {
        if let Some(id) = id
            && !super::catalog().items.contains_key(id)
        {
            return None;
        }
        out.push(json!(["hold", "unmeasured", op, id]));
    }
    Some(out)
}

pub(super) fn costs(g: &Graph) -> Option<Vec<Value>> {
    let batch = g.pending_batch();
    let mut rows = vec![
        json!([
            "epoch",
            g.epoch,
            "pins",
            observe::pins(g).ok()?,
            "authority",
            []
        ]),
        json!([
            "rank1",
            "batch.items",
            "ordered_ns",
            batch.ranks.len(),
            "unverified"
        ]),
    ];
    for group in groups(g, &batch.ranks) {
        let first = *group.first()?;
        let ranks: Vec<_> = group.iter().map(|i| i + 1).collect();
        rows.push(json!([first + 1, ranks]));
    }
    Some(rows)
}

pub(super) fn query(g: &Graph, op: &str, args: &[Value]) -> Option<Vec<Value>> {
    match op {
        "lookup" if args.len() == 2 || args == [json!("index")] => {
            crate::native::duel::columns::lookup::view::query(g, args)
        }
        "columns" | "resident" | "heap" | "restart" | "lookup" => {
            let [id] = args else { return None };
            let id = id.as_str()?;
            if id == "summary" || (op == "lookup" && id == "table") {
                return None;
            }
            columns(g, op, Some(id))
        }
        "claim_build" if args.len() == 1 => crate::report::claim::rows(g, args.first()),
        "push_range" if args.len() == 1 => g.push_rows(args.first()),
        "event_history" | "event_pick" | "event_resume" | "history_join" => {
            crate::native::duel::history_query(g, op, args)
        }
        "preview_group" | "preview_window" | "preview_rows" | "replay_cover" => {
            let [family] = args else { return None };
            let name = family.as_str()?;
            if let Some(pair) = &g.replica
                && op == "replay_cover"
                && name == "route"
            {
                return pair.decisions("ledger", Some(op));
            }
            let rows: Vec<_> = g
                .ledger
                .as_ref()?
                .as_array()?
                .iter()
                .filter(|r| r[0] == op && r[1] == name)
                .cloned()
                .collect();
            (!rows.is_empty()).then_some(rows)
        }
        "replicate" => crate::advance::repeat::query(g, args),
        "optimize" => crate::native::duel::columns::optimize::query(g, args),
        "admission" => crate::plan::admission::query(g, args),
        "screen" => g.screen(args),
        "spread" => g.spread(args),
        "phase_rebind" => crate::native::duel::rebind(g, args),
        "decide" => crate::native::duel::columns::samples::decision::query(g, args),
        "pairs" => g.paired.query(args, g.ledger.as_ref()),
        "gaps" => super::gaps::rows(g, args),
        "frontier" => {
            let [n] = args else { return None };
            pack::frontier(
                &groups(g, &g.pending_batch().ranks),
                usize::try_from(n.as_u64()?).ok()?,
            )
        }
        "refill" => refill::refill(g, args),
        "resume" => refill::resume(g, args),
        "handoff" => refill::handoff(g, args),
        "mask" => checks::compact(g, args),
        "scope" => super::claims::scope(g, args),
        "affected" => checks::affected(g, args),
        "speed" => speed::compare(&g.epoch, args),
        "pack" => weighted(g, args),
        _ => None,
    }
}

fn weighted(g: &Graph, args: &[Value]) -> Option<Vec<Value>> {
    let [workers, epoch, values] = args else {
        return None;
    };
    let workers = usize::try_from(workers.as_u64()?).ok()?;
    if !(1..=32).contains(&workers) {
        return None;
    }
    if epoch.as_str()? != g.epoch {
        return Some(vec![json!(["hold", "stale", ["work", "costs"]])]);
    }
    if observe::pins(g).ok()? != 0 {
        return Some(vec![json!(["hold", "pins", ["work", "pins"]])]);
    }
    let ranks = &g.pending_batch().ranks;
    let ns = values.as_array()?;
    if ns.len() != ranks.len() || ns.is_empty() {
        return None;
    }
    let weights: BTreeMap<usize, u64> = ranks
        .iter()
        .copied()
        .zip(ns)
        .map(|(i, t)| Some((i, t.as_u64().filter(|v| *v != 0)?)))
        .collect::<Option<_>>()?;
    let units = groups(g, ranks);
    let before = pack::pack(units.clone(), workers, &BTreeMap::new())?;
    let slots = pack::pack(units, workers, &weights)?;
    let loads = |lanes: &[Vec<usize>]| {
        lanes
            .iter()
            .map(|lane| {
                lane.iter()
                    .try_fold(0u64, |n, i| n.checked_add(*weights.get(i)?))
            })
            .collect::<Option<Vec<_>>>()
    };
    let old = loads(&before)?.into_iter().max()?;
    let current = loads(&slots)?;
    let new = *current.iter().max()?;
    if new > old {
        return None;
    }
    let ticket = hash(&serde_json::to_vec(&("pack/1", &g.epoch, workers, ranks, ns, &slots)).ok()?);
    let mut rows = vec![
        json!({"estimate_ns":[old,new],"scheduled":ranks.len(),"source":"caller",
        "ticket":&ticket[..32],"dispatch":false,"promote":false}),
    ];
    for (i, (lane, load)) in slots.iter().zip(current).enumerate() {
        if lane.is_empty() {
            rows.push(json!([i, "idle", "no_unowned_family"]));
        } else {
            let ids: Vec<_> = lane.iter().map(|r| *r + 1).collect();
            rows.push(json!([i, load, ids]));
        }
    }
    Some(rows)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn proposed_costs_cannot_overwrite_rank_identity_or_unpin_checks() {
        let mut g = Graph {
            epoch: "a".repeat(64),
            ..Graph::default()
        };
        let peers: Value =
            serde_json::from_str(include_str!("../../../../ci/source.json")).unwrap();
        g.repos.insert("wtn-zyme".into(), "1".repeat(40));
        for p in peers.as_array().unwrap() {
            g.repos
                .insert(p[0].as_str().unwrap().into(), p[2].as_str().unwrap().into());
        }
        let costs = g.work_rows(&json!("costs")).unwrap();
        let expected: Vec<_> = g.pending_batch().ranks.iter().map(|n| n + 1).collect();
        assert_eq!(costs[1][3], expected.len());
        let weights: Vec<_> = expected.iter().map(|r| 1 + (*r % 13)).collect();
        let mut input = json!(["pack", 6, costs[0][1], weights]);
        let rows = g.work_rows(&input).unwrap();
        assert_eq!(rows[0]["promote"], false);
        assert_eq!(rows[0]["dispatch"], false);
        let mut seen: Vec<_> = rows[1..]
            .iter()
            .filter_map(|r| r[2].as_array())
            .flatten()
            .map(|r| r.as_u64().unwrap() as usize)
            .collect();
        seen.sort_unstable();
        assert_eq!(seen, expected);
        let ticket = &rows[0]["ticket"];
        input[3][0] = json!(18);
        assert_ne!(g.work_rows(&input).unwrap()[0]["ticket"], *ticket);
        input[3][0] = json!(0);
        assert!(g.work_rows(&input).is_none());
        input[3] = json!([1]);
        assert!(g.work_rows(&input).is_none());
        g.repos.remove("lines");
        assert_eq!(g.work_rows(&input).unwrap()[0][1], "pins");
        g.epoch = "b".repeat(64);
        assert_eq!(g.work_rows(&input).unwrap()[0][1], "stale");
    }
}
