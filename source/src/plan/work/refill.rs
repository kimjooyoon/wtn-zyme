use crate::{BTreeSet, Graph, Value, hash, json};

fn index(v: &Value) -> Option<usize> {
    usize::try_from(v.as_u64()?).ok()
}

fn pair(v: &Value) -> Option<(usize, usize)> {
    let [lane, id] = v.as_array()?.as_slice() else {
        return None;
    };
    Some((index(lane)?, index(id)?))
}

fn stamp(groups: &[Vec<usize>], fields: &[Value]) -> Option<String> {
    Some(hash(
        &serde_json::to_vec(&("work/resume/1", groups, fields)).ok()?,
    ))
}

fn attach(rows: &mut Vec<Value>, state: Value) -> Option<()> {
    rows[0]["resume"] = state;
    let tag = "0".repeat(32);
    let first = (&tag, rows.len(), (&tag, 1), [&rows[0]]);
    if serde_json::to_vec(&first).ok()?.len() >= 768 {
        let state = rows[0].as_object_mut()?.remove("resume")?;
        rows.push(json!(["resume", state]));
    }
    Some(())
}

pub(super) fn refill(g: &Graph, args: &[Value]) -> Option<Vec<Value>> {
    refill_rows(g, args, None)
}

pub(super) fn resume(g: &Graph, args: &[Value]) -> Option<Vec<Value>> {
    let [state, finished] = args else {
        return None;
    };
    let (seal, fields) = state.as_array()?.split_last()?;
    let finished = finished.as_array()?;
    if finished.is_empty() || fields.first()?.as_str()? != g.epoch {
        return None;
    }
    refill_rows(g, fields, Some((seal.as_str()?, finished)))
}

fn refill_rows(g: &Graph, args: &[Value], receipt: Option<(&str, &[Value])>) -> Option<Vec<Value>> {
    let [epoch, workers, completed, active] = args else {
        return None;
    };
    let epoch = epoch.as_str()?;
    let workers = index(workers).filter(|n| (1..=32).contains(n))?;
    let completed = completed.as_array()?;
    let active = active.as_array().filter(|pairs| pairs.len() <= workers)?;
    let mut summary = json!({"snapshot":g.epoch,"unclaimed":null,"dispatch":false,"promote":false});
    let pinned = matches!(super::observe::pins(g), Ok(0));
    if !pinned || epoch != g.epoch {
        summary["hold"] = json!(if pinned { "stale" } else { "pins" });
        return Some(vec![summary]);
    }

    let groups = super::groups(g, &g.pending_batch().ranks);
    if completed.len() + active.len() > groups.len() {
        return None;
    }
    let mut open = BTreeSet::new();
    for group in &groups {
        if !open.insert(group.iter().min()?.checked_add(1)?) {
            return None;
        }
    }
    let mut closed = BTreeSet::new();
    for id in completed {
        let id = index(id)?;
        if !open.remove(&id) {
            return None;
        }
        closed.insert(id);
    }
    let mut slots = vec![None; workers];
    for entry in active {
        let (worker, id) = pair(entry)?;
        if slots.get_mut(worker)?.replace(id).is_some() || !open.remove(&id) {
            return None;
        }
    }
    if let Some((seal, finished)) = receipt {
        if finished.len() > active.len()
            || (!open.is_empty() && active.len() != workers)
            || stamp(&groups, args)? != seal
        {
            return None;
        }
        for entry in finished {
            let (worker, id) = pair(entry)?;
            if slots.get_mut(worker)?.take()? != id {
                return None;
            }
            closed.insert(id);
        }
    }

    let mut rows = Vec::with_capacity(workers + 1);
    summary["advisory"] = json!(true);
    summary["exclusive"] = json!(false);
    rows.push(summary);
    let mut assigned = Vec::with_capacity(workers);
    for (worker, current) in slots.into_iter().enumerate() {
        let (status, id) = if let Some(id) = current {
            ("active", id)
        } else if let Some(id) = open.pop_first() {
            ("next", id)
        } else {
            rows.push(json!([worker, "parked", "no_unowned_group"]));
            continue;
        };
        assigned.push([worker, id]);
        rows.push(json!([worker, status, id]));
    }
    rows[0]["unclaimed"] = json!(open.len());
    let mut fields = vec![
        json!(g.epoch),
        json!(workers),
        json!(closed),
        json!(assigned),
    ];
    fields.push(json!(stamp(&groups, &fields)?));
    attach(&mut rows, Value::Array(fields))?;
    Some(rows)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pinned() -> Graph {
        let mut g = Graph {
            epoch: "b".repeat(64),
            ..Graph::default()
        };
        let pins: Value = serde_json::from_str(include_str!("../../../../ci/source.json")).unwrap();
        g.repos.insert("wtn-zyme".into(), "a".repeat(40));
        for pin in pins.as_array().unwrap() {
            g.repos.insert(
                pin[0].as_str().unwrap().into(),
                pin[2].as_str().unwrap().into(),
            );
        }
        g
    }

    fn ids(g: &Graph) -> Vec<usize> {
        let mut ids: Vec<_> = super::super::groups(g, &g.pending_batch().ranks)
            .iter()
            .map(|group| group.iter().min().unwrap() + 1)
            .collect();
        ids.sort_unstable();
        ids
    }

    #[test]
    fn released_workers_take_the_earliest_unowned_groups_without_mutating_the_graph() {
        let mut g = pinned();
        let original = ids(&g);
        let file = "wtn-zyme/tests/joint.rs";
        g.data.files.insert(file.into());
        for &id in &[original[0], original[2]] {
            g.data
                .link(&crate::plan::catalog().order[id - 1], "checked_by", file);
        }
        let jobs = ids(&g);
        assert!(!jobs.contains(&original[2]));
        let query = [
            json!(g.epoch),
            json!(3),
            json!([jobs[1]]),
            json!([[1, jobs[0]]]),
        ];
        let rows = refill(&g, &query).unwrap();
        assert_eq!(
            rows,
            vec![
                json!({"snapshot":g.epoch,"unclaimed":jobs.len()-4,"dispatch":false,"promote":false,
                "advisory":true,"exclusive":false,"resume":rows[0]["resume"]}),
                json!([0, "next", jobs[2]]),
                json!([1, "active", jobs[0]]),
                json!([2, "next", jobs[3]]),
            ]
        );
        assert_eq!(refill(&g, &query).unwrap(), rows);
        assert_eq!(ids(&g), jobs);
        let next = [
            json!(g.epoch),
            json!(3),
            json!([jobs[1], jobs[0]]),
            json!([[2, jobs[3]], [0, jobs[2]]]),
        ];
        let resumed = refill(&g, &next).unwrap();
        assert_eq!(resumed[1], json!([0, "active", jobs[2]]));
        assert_eq!(resumed[2], json!([1, "next", jobs[4]]));
        assert_eq!(resumed[3], json!([2, "active", jobs[3]]));
        assert_eq!(resumed[0]["unclaimed"], jobs.len() - 5);
        let mut all = [json!(g.epoch), json!(32), json!(jobs), json!([])];
        let parked = refill(&g, &all).unwrap();
        assert_eq!(parked.len(), 33);
        assert_eq!(parked[0]["unclaimed"], 0);
        for (worker, row) in parked[1..].iter().enumerate() {
            assert_eq!(row, &json!([worker, "parked", "no_unowned_group"]));
        }
        all[2] = json!([original[2]]);
        assert!(refill(&g, &all).is_none());
    }

    #[test]
    fn invalid_claims_and_stale_snapshots_never_offer_work() {
        let mut g = pinned();
        let ids = ids(&g);
        let (a, b) = (ids[0], ids[1]);
        let query = [json!(g.epoch), json!(1), json!([]), json!([])];
        assert_eq!(refill(&g, &query).unwrap()[1], json!([0, "next", a]));
        assert!(refill(&g, &query[..3]).is_none());
        for args in [
            json!([g.epoch, 0, [], []]),
            json!([g.epoch, 33, [], []]),
            json!([g.epoch, 2, null, []]),
            json!([g.epoch, 2, [], false]),
            json!([g.epoch, 2, [a, a], []]),
            json!([g.epoch, 2, [0], []]),
            json!([g.epoch, 2, [], [[0, a], [0, b]]]),
            json!([g.epoch, 2, [], [[0, a], [1, a]]]),
            json!([g.epoch, 2, [a], [[1, a]]]),
            json!([g.epoch, 2, [], [[0, 0]]]),
            json!([g.epoch, 2, [], [[2, a]]]),
            json!([g.epoch, 2, [], [[1, a, b]]]),
            json!([g.epoch, 2, [], [["0", a]]]),
            json!([g.epoch, 2, [1.0], []]),
        ] {
            assert!(refill(&g, args.as_array().unwrap()).is_none(), "{args}");
        }
        g.epoch = "c".repeat(64);
        for reason in ["stale", "pins"] {
            let rows = refill(&g, &query).unwrap();
            assert_eq!(
                rows,
                vec![json!({"snapshot":g.epoch,"hold":reason,"unclaimed":null,
                "dispatch":false,"promote":false})]
            );
            g.repos.remove("wtn-zyme");
        }
    }

    fn initial(g: &Graph, jobs: &[usize]) -> Value {
        let query = [
            json!(g.epoch),
            json!(3),
            json!([jobs[1]]),
            json!([[1, jobs[0]]]),
        ];
        refill(g, &query).unwrap()[0]["resume"].clone()
    }

    #[test]
    fn cumulative_acknowledgements_preserve_other_lanes_and_advisory_replay() {
        let g = pinned();
        let jobs = ids(&g);
        let state = initial(&g, &jobs);
        assert_eq!(state.as_array().unwrap().len(), 5);
        assert_eq!(state[0], g.epoch);
        assert_eq!(state[1], 3);
        assert_eq!(state[2], json!([jobs[1]]));
        assert_eq!(state[3], json!([[0, jobs[2]], [1, jobs[0]], [2, jobs[3]]]));
        let query = [state, json!([[2, jobs[3]], [1, jobs[0]]])];
        let first = resume(&g, &query).unwrap();
        assert_eq!(first, resume(&g, &query).unwrap());
        assert_eq!(first[0]["exclusive"], false);
        assert_eq!(first[0]["advisory"], true);
        assert_eq!(first[1], json!([0, "active", jobs[2]]));
        assert_eq!(first[2], json!([1, "next", jobs[4]]));
        assert_eq!(first[3], json!([2, "next", jobs[5]]));
        let next = &first[0]["resume"];
        assert_eq!(next[2], json!([jobs[0], jobs[1], jobs[3]]));
        assert!(resume(&g, &[next.clone(), query[1].clone()]).is_none());
        let second = resume(&g, &[next.clone(), json!([[0, jobs[2]]])]).unwrap();
        assert_eq!(second[0]["resume"][2], json!(&jobs[..4]));
        assert_eq!(second[0]["unclaimed"], jobs.len() - 7);
        assert_eq!(second[1], json!([0, "next", jobs[6]]));
        assert_eq!(second[2], json!([1, "active", jobs[4]]));
        assert_eq!(second[3], json!([2, "active", jobs[5]]));
        assert!(g.inventory.verified.is_empty());
    }

    #[test]
    fn resume_refuses_missing_or_corrupted_state_and_inexact_acknowledgements() {
        let mut g = pinned();
        let jobs = ids(&g);
        let state = initial(&g, &jobs);
        let ack = json!([[1, jobs[0]]]);
        assert!(resume(&g, std::slice::from_ref(&state)).is_none());
        for bad in [
            json!(null),
            json!([]),
            json!([1, jobs[0]]),
            json!([[1]]),
            json!([[1, jobs[0], 0]]),
            json!([[1, jobs[0]], [1, jobs[0]]]),
            json!([[1, jobs[2]]]),
            json!([[3, jobs[0]]]),
            json!([[1, jobs[4]]]),
            json!([[1, jobs[1]]]),
            json!([[1.0, jobs[0]]]),
        ] {
            assert!(resume(&g, &[state.clone(), bad]).is_none());
        }
        for (path, value) in [
            ("/0", json!("other")),
            ("/1", json!(2)),
            ("/2", json!([])),
            ("/2/0", json!(jobs[4])),
            ("/3", json!([[1, jobs[0]]])),
            ("/3/0/1", json!(jobs[4])),
            ("/3/2/0", json!(0)),
            ("/4", json!("0".repeat(64))),
        ] {
            let mut altered = state.clone();
            *altered.pointer_mut(path).unwrap() = value;
            assert!(resume(&g, &[altered, ack.clone()]).is_none(), "{path}");
        }
        let mut truncated = state.clone();
        truncated.as_array_mut().unwrap().truncate(4);
        assert!(resume(&g, &[truncated, ack.clone()]).is_none());
        g.epoch = "d".repeat(64);
        assert!(resume(&g, &[state, ack]).is_none());
    }

    #[test]
    fn snapshot_also_binds_nonleader_ranks_and_pins() {
        let mut g = pinned();
        let jobs = ids(&g);
        let query = [initial(&g, &jobs), json!([[1, jobs[0]]])];
        let rank = g
            .pending_batch()
            .ranks
            .into_iter()
            .find(|i| !jobs.contains(&(i + 1)))
            .unwrap();
        g.inventory
            .verified
            .insert(crate::plan::catalog().order[rank].clone());
        assert_eq!(&ids(&g)[..4], &jobs[..4]);
        assert!(resume(&g, &query).is_none());
        g.inventory.verified.clear();
        g.repos.remove("wtn-zyme");
        let hold = resume(&g, &query).unwrap();
        assert_eq!(hold.len(), 1);
        assert_eq!(hold[0]["hold"], "pins");
        assert!(hold[0].get("resume").is_none());
    }

    #[test]
    fn oversized_summary_moves_only_the_cursor_to_a_tagged_last_row() {
        let mut g = pinned();
        g.epoch = "e".repeat(360);
        let jobs = ids(&g);
        let rows = refill(&g, &[json!(g.epoch), json!(2), json!([]), json!([])]).unwrap();
        assert_eq!(rows.len(), 4);
        assert!(rows[0].get("resume").is_none());
        assert_eq!(rows[3][0], "resume");
        let next = resume(&g, &[rows[3][1].clone(), json!([[0, jobs[0]]])]).unwrap();
        assert_eq!(next[1], json!([0, "next", jobs[2]]));
        assert_eq!(next[2], json!([1, "active", jobs[1]]));
        assert_eq!(next[3][1][2], json!([jobs[0]]));
    }

    #[test]
    fn inline_state_fits_the_default_first_page_including_newline() {
        let tag = "0".repeat(32);
        let frame = json!([tag, 2, [tag, 1], [{"resume":""}]]);
        let room = 768 - frame.to_string().len() - 1;
        for n in [room, room + 1] {
            let mut rows = vec![json!({}), json!([0, "next", 1])];
            let state = json!("a".repeat(n));
            attach(&mut rows, state.clone()).unwrap();
            if n == room {
                assert_eq!(rows.len(), 2);
                assert_eq!(rows[0]["resume"], state);
            } else {
                assert_eq!(rows[0], json!({}));
                assert_eq!(rows[2], json!(["resume", state]));
            }
        }
    }
}
