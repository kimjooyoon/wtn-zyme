use super::{PAIRS, PARTS, READ, Row, Spec, Value, hash, history, phase};
use phase::events::snapshot::stage;

pub(super) fn no_loss(score: &Value) -> Option<bool> {
    let reasons = score["reasons"].as_array()?;
    Some(match reasons.as_slice() {
        [] => true,
        [only] => only == "no_drop_gt_3pct",
        _ => false,
    })
}

pub(crate) fn contrast(a: &[Row; PAIRS], b: &[Row; PAIRS]) -> Option<[Row; PAIRS]> {
    if a.iter().zip(b).any(|(x, y)| x[..4] != y[..4]) {
        return None;
    }
    Some(std::array::from_fn(|i| {
        [a[i][0], a[i][1], a[i][4], a[i][5], b[i][4], b[i][5]]
    }))
}

fn unique<'a>(rows: &[&'a Value], f: impl Fn(&Value) -> bool) -> Option<&'a Value> {
    let mut it = rows.iter().copied().filter(|x| f(x));
    let one = it.next()?;
    it.next().is_none().then_some(one)
}

fn points(
    rows: &[&Value],
    spec: Spec,
    part: &str,
    ptr: &Value,
    m: &Value,
    peer: Option<&Value>,
) -> Option<()> {
    let (name, op, _, base, _) = spec;
    let plain = base == READ || name == "event_commit";
    for (which, data) in [("WTN", Some(m)), ("128", peer)] {
        let Some(s) = data else { continue };
        for j in 0..2 {
            let metric = &s["metrics"][j];
            let row = unique(rows, |v| {
                v[1] == part
                    && if plain {
                        v[2] == op && v[3] == *metric
                    } else if peer.is_some() {
                        v[2] == which && v[3] == *metric
                    } else {
                        v[2] == *metric
                    }
            })?;
            let pos = if plain || peer.is_some() { 4 } else { 3 };
            if row.as_array()?.len() != pos + 3
                || row[pos] != s["baseline"][j]
                || row[pos + 1] != s["candidate"][j]
                || row[pos + 2] != s["ratio_milli"][j]
            {
                return None;
            }
        }
    }
    if plain {
        let row = unique(rows, |r| r[1] == part && r[2] == op && r[3].is_boolean())?;
        if row[3] != m["eligible"]
            || row[4] != m["reasons"]
            || row[5] != m["speed_1000x"]
            || row[6] != m["memory_1000x"]
        {
            return None;
        }
    } else {
        let row = unique(rows, |r| r[1] == part && r[2] == "pairs")?;
        if row[3] != *ptr
            || row[4] != m["eligible"]
            || row[5] != m["reasons"]
            || row.get(6) != peer.map(|p| &p["reasons"])
        {
            return None;
        }
    }
    Some(())
}

fn subject<'a>(
    spec: Spec,
    i: usize,
    events: &'a Value,
    rows: &[&Value],
    ptr: &Value,
) -> Option<&'a Value> {
    let (name, _, slot, base, _) = spec;
    let part = PARTS[i];
    let input = if slot == 0 { events } else { &events[slot] };
    let raw = &input[2][i];
    if base == READ {
        let id = usize::try_from(raw[0].as_u64()?).ok()?;
        if history::partition(id) != Some(part) || !history::slots().contains(&(slot, name)) {
            return None;
        }
        let r = unique(rows, |r| r[1] == part && r[2] == id)?;
        let c = unique(rows, |r| r[1] == "case" && r[2] == id)?;
        let data = &input[1][id];
        let key = &data[0];
        if r[3] != *ptr
            || *ptr != format!("/ledger/raw/phase/3/{slot}/2/{i}/1")
            || !crate::record::digest(&key[1])
            || c[3] != key[1]
            || c[4] != key[4]
            || c[5] != data[1]
            || c[6] != data[2]
            || c[7] != data[3]
            || c.get(8) != key.get(5)
        {
            return None;
        }
        return Some(key);
    }
    let key = &raw[0];
    if slot == 11 {
        if ptr != &stage::paths(i)[0] || !crate::record::digest(key) {
            return None;
        }
        let field = unique(rows, |r| r[1] == part && r[2] == "shape")?;
        if field[3] != events[10][2][i][0] || field[7] != raw[1][1][0] || field[8] != raw[1][1][1] {
            return None;
        }
        return Some(key);
    }
    let prefix = if slot == 0 {
        String::new()
    } else {
        format!("/{slot}")
    };
    if *ptr != format!("/ledger/raw/phase/3{prefix}/2/{i}/2") {
        return None;
    }
    let ok = match slot {
        0 | 6 => {
            let field = unique(rows, |r| r[1] == part && crate::record::digest(&r[2]))?;
            *key == field[2] && (slot != 0 || field[4] == *ptr)
        }
        8 => {
            let field = unique(rows, |r| r[1] == part && r[2] == "binding")?;
            events[6][2][i][0] == field[3] && *key == field[4]
        }
        9 => {
            let a = unique(rows, |r| {
                r[1] == part && r[2] == "before_delta_after_rpc_payload"
            })?;
            let b = unique(rows, |r| r[1] == part && r[2] == "seal_ticket_frame_read")?;
            key.as_array()?.len() == 13
                && key.as_array()?[4..9] == a.as_array()?[3..]
                && key.as_array()?[9..] == b.as_array()?[3..]
        }
        10 => *key == unique(rows, |r| r[1] == part && r[2] == "layout")?[3],
        _ => false,
    };
    (ok && (slot == 9 || crate::record::digest(key))).then_some(key)
}
pub(super) fn check(
    spec: Spec,
    i: usize,
    events: &Value,
    pages: &[Value],
    ptr: &Value,
    m: &Value,
    peer: Option<&Value>,
) -> Option<(String, String)> {
    let (name, op, _, base, _) = spec;
    let rows: Vec<_> = pages.iter().filter(|v| v[0] == name).collect();
    let contract = unique(&rows, |v| v[1] == "scope" || v[1] == "contract")?;
    if base == READ {
        let shape = if name == "history_join" {
            "saved_129_with_120"
        } else {
            "prepared_inputs"
        };
        if contract[2] != "wtn.snapshot_prefixes" || contract[3] != op || contract[4] != shape {
            return None;
        }
    } else if contract[2] != base
        || match name {
            "event_program" => contract[5] != 128 || contract[6] != op,
            "event_stage" => contract[3] != "release_144+142",
            _ => contract[3] != op,
        }
    {
        return None;
    }
    let subject = subject(spec, i, events, &rows, ptr)?;
    points(&rows, spec, PARTS[i], ptr, m, peer)?;
    let workload = if spec.2 == 11 {
        let shape = unique(&rows, |r| r[1] == PARTS[i] && r[2] == "shape")?;
        if shape.as_array()?.len() != 9
            || [3, 7, 8].iter().any(|&j| !crate::record::digest(&shape[j]))
        {
            return None;
        }
        shape
    } else {
        subject
    };
    let identity = hash(&serde_json::to_vec(&(spec, PARTS[i], workload, ptr)).ok()?);
    Some((
        identity,
        hash(
            &serde_json::to_vec(&(
                "zyme.ledger.decision.1",
                &pages[0],
                spec,
                PARTS[i],
                subject,
                ptr,
            ))
            .ok()?,
        ),
    ))
}
