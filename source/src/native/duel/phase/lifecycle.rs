use super::*;
use std::collections::BTreeSet;
use wtn_zyme::{
    Agent,
    book::phase::{Plan, seal},
};

pub(super) const HISTORY: &[u8] =
    include_bytes!("../../../../../ecosystem/equivalence/boundaries.json");
pub(super) const SCHEMA: &[u8] = include_bytes!("../../../../../streams/target.json");

pub(super) fn source(tx: &[Value], ids: &[Value], schema: &Value) -> Result<Value> {
    let mut code = vec![];
    for event in tx {
        let [op, args @ ..] = event.as_array().ok_or("history_event")?.as_slice() else {
            return Err("history_event".into());
        };
        let index = op.as_u64().ok_or("history_index")? as usize;
        let types = schema[index][3]
            .as_array()
            .ok_or("history_verb")?
            .iter()
            .find(|sig| {
                sig.as_array().is_some_and(|fields| {
                    fields.len() == args.len()
                        && args.iter().enumerate().all(|(i, v)| {
                            if v.is_number() {
                                sig[i] == 0
                            } else if v.is_string() {
                                sig[i] == 1 || sig[i] == 2
                            } else {
                                sig[i] == v[0]
                            }
                        })
                })
            })
            .ok_or("history_signature")?;
        let mut inputs = vec![];
        for (i, v) in args.iter().enumerate() {
            if let Some(name) = v.as_str() {
                let key = ids
                    .iter()
                    .position(|x| x == v)
                    .map(|j| format!("c{j}"))
                    .unwrap_or_else(|| name.to_owned());
                code.push(json!([0, types[i], key.as_bytes()]));
            } else if v.is_number() {
                code.push(json!([0, 0, v]));
            } else if types[i] == 0 {
                let spec: Value = serde_json::from_slice(include_bytes!(
                    "../../../../../ecosystem/equivalence/protocol.json"
                ))?;
                let at = code.len();
                code.push(json!([0, 0, v[1]]));
                code.push(json!([0, 0, v[2]]));
                code.push(json!([4, spec["kernel"], [at, at + 1]]));
            } else {
                check(matches!(types[i].as_u64(), Some(3..=5)), "history_kind")?;
                code.push(json!([
                    0,
                    3,
                    hex::decode(v[1].as_str().ok_or("history_data")?)?
                ]));
                if types[i] != 3 {
                    code.push(json!([if types[i] == 4 { 2 } else { 3 }, code.len() - 1]));
                }
            }
            inputs.push(code.len() - 1);
        }
        code.push(json!([5, op, inputs]));
    }
    Ok(json!([2, code]))
}

pub(super) fn prepare(agent: &mut Agent, src: &Value) -> Result<(Value, Vec<u8>)> {
    let spec = agent
        .request(&json!([45, src]))
        .map_err(|_| "history_plan")?;
    let emitted = agent
        .request(&json!([46, spec[1], src, []]))
        .map_err(|_| "history_emit")?;
    Ok((spec[1].clone(), serde_json::from_value(emitted[1].clone())?))
}

pub(super) fn snapshot(bin: &Path, dir: &Path, frame: &[u8], cap: usize) -> Result<launch::Output> {
    view(bin, dir, frame, cap, "112")
}
fn view(bin: &Path, dir: &Path, frame: &[u8], cap: usize, op: &str) -> Result<launch::Output> {
    let mut c = Command::new(bin);
    c.arg(op)
        .arg(dir)
        .arg(hex::encode(seal(frame)))
        .args(["0", "8"]);
    launch::capture(c, dir, frame, cap)
}

fn compare(out: launch::Output, expected: &[u8]) -> Result<()> {
    check(
        out.status.success() && out.stderr.is_empty() && out.stdout == expected,
        "history_snapshot",
    )
}

pub(super) fn verify(bins: Option<(&Path, &Path)>) -> Result<Value> {
    let data: Value = serde_json::from_slice(HISTORY)?;
    let schema: Value = serde_json::from_slice(SCHEMA)?;
    let steps = data["history"].as_array().ok_or("history_steps")?;
    let ids = data["ids"]
        .as_array()
        .filter(|v| v.len() == 8)
        .ok_or("history_ids")?;
    let mut agent = Agent::open(None).map_err(|_| "history_agent")?;
    let mut trace = vec![];
    let mut known = BTreeSet::new();
    let (mut accepted, mut denied, mut stale, mut bytes) = (0, 0, 0, 0);
    let dir = bins.map(|_| launch::fresh(b"")).transpose()?;
    let mut ledger = Vec::new();
    let args = (0..9)
        .rev()
        .chain((0..8).flat_map(|i| std::iter::repeat_n(i, 22)))
        .map(|i| format!(" c{i}"))
        .collect::<String>();
    let queries = QUERIES.map(|q| format!("{q}{args}\n")).join("");
    let mut previous: Option<Vec<u8>> = None;
    for step in steps {
        let [day, reject, labels, tx @ ..] = step.as_array().ok_or("history_row")?.as_slice()
        else {
            return Err("history_row".into());
        };
        let day = day.as_u64().ok_or("history_day")?;
        let ok = reject == 0;
        let (_, batch) = prepare(&mut agent, &source(tx, ids, &schema)?)?;
        if ok {
            ledger.extend_from_slice(&batch);
            accepted += tx.len();
            stale += usize::from(previous.is_some());
        } else {
            denied += 1;
        }
        let revision = hash(&ledger);
        let q = json!([64, 112, revision, 7, [[8, -1, 9, 1], [0, 1, 8, 22]], 1024]);
        let compiled = agent.request(&q).map_err(|_| "history_compile")?;
        let frame = hex::decode(compiled[5].as_str().ok_or("history_frame")?)?;
        let plan = Plan::open(&frame, &seal(&frame)).map_err(|_| "history_plan")?;
        let mut names = [None; 9];
        let mut counts = json!({"missing":1});
        for (i, id) in labels
            .as_array()
            .filter(|v| v.len() == 8)
            .ok_or("history_states")?
            .iter()
            .enumerate()
        {
            let index = id.as_u64().ok_or("history_label")? as usize;
            let name = data["states"][index].as_str().ok_or("history_phase")?;
            known.insert(name);
            counts[name] = (counts[name].as_u64().unwrap_or_default() + 23).into();
            names[i] = Some(name);
        }
        let expected = plan
            .render(day, |i| names[usize::from(i)])
            .map_err(|_| "history_render")?;
        let totals: Value =
            serde_json::from_slice(expected.split(|b| *b == 10).next().ok_or("history_first")?)?;
        check(
            totals == json!({"counts":counts,"day":day}),
            "history_totals",
        )?;
        if let (Some((wt, zy)), Some(root)) = (bins, &dir) {
            let path = &root.0;
            let ack = launch::run(wt, 0, path, &batch, 2048)?;
            let receipt: Value = serde_json::from_slice(&ack.stdout)?;
            check(
                ack.stderr.is_empty()
                    && if ok {
                        ack.status.success()
                            && receipt["added"] == tx.len()
                            && receipt.get("error").is_none()
                    } else {
                        ack.status.code() == Some(1)
                            && receipt["error"] == "refused"
                            && receipt["statement"] == *reject
                            && receipt.get("added").is_none()
                    },
                "history_accept",
            )?;
            launch::image(path, &ledger)?;
            for mode in ["112", "125"] {
                if let Some(old) = &previous {
                    let result = view(zy, path, old, expected.len(), mode)?;
                    if ok {
                        check(
                            result.status.code() == Some(1)
                                && result.stdout.is_empty()
                                && result.stderr == b"[-1,19,0]\n",
                            "history_stale",
                        )?;
                    } else {
                        compare(result, &expected)?;
                    }
                }
                compare(view(zy, path, &frame, expected.len(), mode)?, &expected)?;
                launch::image(path, &ledger)?;
            }
            compare(
                launch::run(wt, 1, path, queries.as_bytes(), expected.len())?,
                &expected,
            )?;
            sweep::control(wt, zy, path, &ledger, day, &names)?;
            launch::image(path, &ledger)?;
        }
        bytes += expected.len();
        trace.push((
            day,
            reject,
            hash(&batch),
            revision,
            hash(&frame),
            hash(&expected),
        ));
        previous = Some(frame);
    }
    check(
        (accepted, denied, known.len(), stale, steps.len()) == (45, 4, 11, 12, 17),
        "history_cover",
    )?;
    let digest = hash(&serde_json::to_vec(&(hash(queries.as_bytes()), trace))?);
    Ok(json!([
        steps.len(),
        accepted,
        denied,
        known.len(),
        steps.len() * 3,
        stale,
        bytes,
        digest
    ]))
}
