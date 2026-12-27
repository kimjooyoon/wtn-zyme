use serde_json::{Value, json};
use std::{
    collections::BTreeSet,
    sync::{
        Arc, RwLock,
        mpsc::{Receiver, SyncSender, sync_channel},
    },
    thread,
};
use wtn_zyme::Agent;

const READERS: usize = 256;
const STACK: usize = 1 << 20;
type Tuple = [u64; 3];
const BEFORE: Tuple = [7, 3, 1];
const AFTER: Tuple = [8, 4, 2];
type Trial<T> = Result<T, &'static str>;
type Head = RwLock<Arc<Value>>;
type Host = [usize; 4];

fn host(i: usize) -> Host {
    [5, i + 1, i + 1, 3 + i / READERS]
}

fn fragments(agent: &mut Agent, mut response: Value) -> Trial<Value> {
    let mut body = String::new();
    let id = response["next"]["get"].as_u64().ok_or("handoff_ref")?;
    for _ in 0..16 {
        if response["next"] != json!({"get":id,"from":0,"at":body.len()}) {
            return Err("handoff_position");
        }
        let mut q = response["next"].take();
        q["remaining"] = json!(65536);
        q["tokens"] = json!(4096);
        response = agent.tool(&q);
        let part = response["part"].as_str().ok_or("handoff_fragment")?;
        if part.is_empty() || part.len() > 4096 || body.len() + part.len() > 65536 {
            return Err("handoff_bytes");
        }
        body.push_str(part);
        if response.get("next").is_none() {
            return serde_json::from_str(&body).map_err(|_| "handoff_json");
        }
    }
    Err("handoff_limit")
}

fn task(agent: &mut Agent, op: &str, args: Value) -> Trial<Value> {
    let mut reply = agent
        .request(&json!([63, ["run", op, args], 4096]))
        .map_err(|_| "task")?;
    if reply[0] != 63 || reply[1].get("fault").is_some() {
        return Err("epoch_task");
    }
    let mut row = if reply[1].get("next").is_some() {
        if op != "epoch_handoff" || reply[1].get("data").is_some() {
            return Err("unexpected_fragment");
        }
        fragments(agent, reply[1].take())?
    } else {
        let Some([one]) = reply[1]["data"].as_array_mut().map(Vec::as_mut_slice) else {
            return Err("epoch_rows");
        };
        one.take()
    };
    if row["authority"] != "none" || row["dispatch"] != false {
        return Err("epoch_authority");
    }
    row.get_mut("preview")
        .map(Value::take)
        .ok_or("epoch_preview")
}

fn image(head: &Head) -> Trial<Arc<Value>> {
    Ok(Arc::clone(&*head.read().map_err(|_| "epoch_read")?))
}

fn pin(agent: &mut Agent, root: &Value, owner: Host) -> Trial<Value> {
    let mut share = task(agent, "epoch_share", json!([root, [owner]]))?;
    if share[0] != root[1]
        || share[1].as_array().map(Vec::len) != Some(1)
        || share[1][0][0] != root[1]
    {
        return Err("epoch_pin");
    }
    Ok(share[1][0].take())
}

fn observe(
    agent: &mut Agent,
    root: &Value,
    owner: Host,
    pin: &Value,
    keys: [u64; 3],
) -> Trial<Tuple> {
    let view = task(agent, "epoch_get", json!([root, owner, pin, keys]))?;
    let (rev, rows, []): (u64, [[u64; 4]; 3], [u64; 0]) =
        serde_json::from_value(view).map_err(|_| "epoch_tuple")?;
    if root[1] != rev {
        return Err("epoch_revision");
    }
    let mut values = [None; 2];
    for (key, [id, part, group, value]) in keys.into_iter().zip(rows) {
        let slot = match key {
            10 => 0,
            20 => 1,
            _ => return Err("epoch_key"),
        };
        if [id, part, group] != [key, 1, 1]
            || values[slot]
                .replace(value)
                .is_some_and(|prior| prior != value)
        {
            return Err("epoch_lookup");
        }
    }
    let [Some(left), Some(right)] = values else {
        return Err("epoch_keys");
    };
    Ok([rev, left, right])
}

struct Observed {
    before: Tuple,
    race: Tuple,
    pinned: Tuple,
    after_ack: Tuple,
}

enum Step {
    Race,
    Resume(Value),
}

fn reader(
    i: usize,
    head: &Head,
    ready: SyncSender<(usize, Value)>,
    steps: Receiver<Step>,
) -> Trial<Observed> {
    let mut agent = Agent::open(None).map_err(|_| "reader_open")?;
    let owner = host(i);
    let old = image(head)?;
    let saved = pin(&mut agent, &old, owner)?;
    let before = observe(&mut agent, &old, owner, &saved, [10, 20, 10])?;
    let page = task(
        &mut agent,
        "epoch_page",
        json!([*old, owner, saved, null, 1]),
    )?;
    if page[0] != 7
        || page[1] != json!([[10, 1, 1, 3]])
        || page[2][0] != 1
        || task(&mut agent, "epoch_ack", json!([owner, [5, 8], [*old]]))? != json!(["wait", 8])
    {
        return Err("epoch_before");
    }
    ready
        .send((i, json!([owner, saved, page[2]])))
        .map_err(|_| "reader_ready")?;
    drop(ready);
    let Ok(Step::Race) = steps.recv() else {
        return Err("race_start");
    };
    let current = image(head)?;
    let selected = if Arc::ptr_eq(&current, &old) {
        saved.clone()
    } else {
        pin(&mut agent, &current, owner)?
    };
    let race = observe(&mut agent, &current, owner, &selected, [20, 10, 20])?;
    drop(current);
    let Ok(Step::Resume(transfer)) = steps.recv() else {
        return Err("handoff_start");
    };
    let pinned = observe(&mut agent, &old, owner, &saved, [10, 20, 20])?;
    let incoming = host(i + READERS);
    let rest = task(
        &mut agent,
        "epoch_page",
        json!([*old, incoming, transfer[0], transfer[1], 1]),
    )?;
    if rest != json!([7, [[20, 1, 1, 1]], null]) {
        return Err("handoff_scan");
    }
    let new = image(head)?;
    let ack = task(
        &mut agent,
        "epoch_ack",
        json!([incoming, [5, 8], [*new, *old]]),
    )?;
    if ack[0] != "ready" || ack[1][0] != 8 {
        return Err("epoch_ack");
    }
    let after_ack = observe(&mut agent, &new, incoming, &ack[1], [20, 10, 10])?;
    Ok(Observed {
        before,
        race,
        pinned,
        after_ack,
    })
}

fn publish(
    head: &Head,
    arrivals: Receiver<(usize, Value)>,
    gates: &[SyncSender<Step>],
) -> Trial<usize> {
    let mut outgoing = vec![Value::Null; READERS];
    let mut handles = BTreeSet::new();
    for (i, reader) in arrivals {
        let name = reader[1][1].as_str().ok_or("reader_handle")?;
        if !outgoing[i].is_null() || !handles.insert(name.to_owned()) {
            return Err("duplicate_reader");
        }
        outgoing[i] = reader;
    }
    let parallel = Arc::strong_count(&*head.read().map_err(|_| "snapshot_lock")?) - 1;
    if handles.len() != READERS || parallel != READERS {
        return Err("reader_overlap");
    }
    let update = Arc::new(json!([5, 8, [[20, 1, 1, 2], [10, 1, 1, 4]]]));
    for gate in gates {
        gate.send(Step::Race).map_err(|_| "reader_start")?;
    }
    let old = {
        let mut live = head.write().map_err(|_| "epoch_publish")?;
        std::mem::replace(&mut *live, Arc::clone(&update))
    };
    let incoming: Vec<_> = (0..READERS)
        .map(|i| host(READERS + (i + 1) % READERS))
        .collect();
    let mut agent = Agent::open(None).map_err(|_| "handoff_open")?;
    let mut handoff = task(
        &mut agent,
        "epoch_handoff",
        json!([[*old, *update], outgoing, incoming]),
    )?;
    if handoff["release_revisions"] != json!([]) || Arc::strong_count(&old) <= READERS {
        return Err("early_release");
    }
    let pins = handoff["replacements"]
        .as_array_mut()
        .ok_or("handoff_pins")?;
    if pins.len() != parallel {
        return Err("handoff_count");
    }
    for (i, pin) in pins.iter_mut().enumerate() {
        gates[(i + 1) % READERS]
            .send(Step::Resume(pin.take()))
            .map_err(|_| "handoff_send")?;
    }
    Ok(parallel)
}

pub(super) fn check() -> crate::Result<Value> {
    let head = Head::new(Arc::new(json!([5, 7, [[10, 1, 1, 3], [20, 1, 1, 1]]])));
    thread::scope(|scope| -> crate::Result<Value> {
        let head = &head;
        let (announce, arrivals) = sync_channel(READERS);
        let mut gates = Vec::with_capacity(READERS);
        let mut workers = Vec::with_capacity(READERS);
        let started = (0..READERS).try_for_each(|i| -> std::io::Result<()> {
            let ready = announce.clone();
            let (gate, steps) = sync_channel(2);
            let worker = thread::Builder::new()
                .stack_size(STACK)
                .spawn_scoped(scope, move || reader(i, head, ready, steps))?;
            workers.push(worker);
            gates.push(gate);
            Ok(())
        });
        drop(announce);
        let overlap = started
            .map_err(|_| "reader_spawn")
            .and_then(|()| publish(head, arrivals, &gates));
        drop(gates);
        let joined: Vec<_> = workers.into_iter().map(|worker| worker.join()).collect();
        let parallel = overlap?;
        let mut before = 0;
        let mut racing = 0;
        let mut pinned = 0;
        let mut after_ack = 0;
        for result in joined {
            let seen = result.map_err(|_| "reader_panic")??;
            before += usize::from(seen.before == BEFORE);
            racing += usize::from(matches!(seen.race, BEFORE | AFTER));
            pinned += usize::from(seen.pinned == BEFORE);
            after_ack += usize::from(seen.after_ack == AFTER);
        }
        let torn = 4 * parallel - before - racing - pinned - after_ack;
        if torn != 0 {
            return Err("torn_snapshot".into());
        }
        Ok(
            json!({"parallel_readers":parallel,"torn_snapshot":torn,"before":before,
            "racing":racing,"pinned":pinned,"after_ack":after_ack}),
        )
    })
}
