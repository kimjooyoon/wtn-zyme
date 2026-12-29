use super::*;
use wtn_zyme::Agent;
#[cfg(test)]
mod tests;

const KEY: &str = "phase_patch";
pub(crate) const FILE: &str = "wtn-zyme/source/src/native/duel/phase/sweep/patch.rs";
pub(crate) const PROOF: (&str, &[u8]) = (
    "proof/ledger/phase_patch.smt2",
    include_bytes!("../../../../../../proof/ledger/phase_patch.smt2"),
);
pub(crate) const PATHS: [&str; 8] = [
    PROOF.0,
    "src/book/phase/batch/compact/patch.rs",
    "src/book/phase/batch/compact/patch/tests.rs",
    "src/agent/context/calls/policy/tranche/phase/patch.rs",
    "tests/capabilities/phase/patch.rs",
    "source/examples/zyme-heap/patch.rs",
    "source/src/native/duel/phase/sweep/patch.rs",
    "source/src/native/duel/phase/sweep/patch/tests.rs",
];

pub(super) fn header() -> Value {
    json!([
        hash(PROOF.1),
        hash(include_bytes!("patch.rs")),
        hash(include_bytes!("lowering.rs")),
        hash(include_bytes!("../../../../../examples/zyme-heap/patch.rs")),
        hash(include_bytes!(
            "../../../../../examples/zyme-heap/lowering.rs"
        )),
        hash(include_bytes!("../../../../../examples/zyme-heap.rs")),
        hash(include_bytes!("../../../../../../perf/src/meter.rs")),
        hash(include_bytes!(
            "../../../../../../src/book/phase/batch/compact/patch.rs"
        )),
        hash(include_bytes!(
            "../../../../../../src/book/phase/batch/compact/solver.rs"
        )),
        hash(include_bytes!(
            "../../../../../../src/book/phase/batch/compact.rs"
        )),
        hash(include_bytes!(
            "../../../../../../src/book/phase/batch/runs/directory.rs"
        )),
        hash(include_bytes!(
            "../../../../../../src/book/phase/batch/runs/cursor/lower.rs"
        )),
        hash(include_bytes!("../events/windows.rs")),
        hash(&serde_json::to_vec(&program::header()).unwrap())
    ])
}
fn prior(i: usize, rows: &Value) -> Result<Value> {
    let mut a = Agent::open(None).map_err(|_| "patch_agent")?;
    Ok(
        a.request(&json!([64, 130, hex::encode([i as u8; 32]), rows, 524288]))
            .map_err(|_| "patch_load")?,
    )
}
pub(super) fn input(i: usize) -> Result<Vec<u8>> {
    let old = prior(i, &json!(batch::spec(i)?))?;
    Ok(serde_json::to_vec(&json!([
        old,
        program::identity(i)?[4],
        1048576
    ]))?)
}

fn verify(i: usize) -> Result<(Value, Value)> {
    let id = program::identity(i)?;
    let bytes = input(i)?;
    let (old, rev, cap): (Value, Value, Value) = serde_json::from_slice(&bytes)?;
    let mut a = Agent::open(None).map_err(|_| "patch_agent")?;
    let mut run = |q: Value| a.request(&q).map_err(|_| "patch_compile");
    let recipe = run(json!([64, 134, old, [], 8192]))?;
    let answer = run(json!([64, 132, rev, recipe, cap]))?;
    let control = run(json!([64, 133, old, 14337]))?;
    let previous = run(json!([64, 132, rev, control[4], cap]))?;
    let mut changed = batch::spec(i)?.to_vec();
    let at = changed[0][3];
    let restore = std::mem::replace(&mut changed[1], [65535, 1, 0, 3]);
    let from = prior(i, &json!(changed))?;
    let delta = json!([[at, 3, [restore]]]);
    let patched = run(json!([64, 134, from, delta, 8192]))?;
    check(
        patched == recipe
            && control[3] == recipe[3]
            && old[4] != answer[4]
            && answer == previous
            && id[4] == rev
            && id[5] == answer[4]
            && hash(&serde_json::to_vec(&answer)?) == id[8],
        "patch_oracle",
    )?;
    Ok((
        json!([hash(&bytes), id[8]]),
        json!([
            recipe[2],
            recipe[3],
            hash(&serde_json::to_vec(&from)?),
            delta
        ]),
    ))
}

pub(in crate::native::duel) fn collect(heap: &Path) -> Result<[Value; 2]> {
    refresh::split(lowering::measure(heap, "139", header(), input)?)
}

pub(in crate::native::duel::phase) fn replay(
    raw: &Value,
    heap: &Value,
    program: Option<&Value>,
) -> Result<Vec<Value>> {
    check(
        raw.as_array().is_some_and(|a| a.len() == 3)
            && raw[0] == header()
            && raw[2] == *heap
            && heap
                .as_str()
                .is_some_and(|s| s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit()))
            && raw[1].as_array().is_some_and(|a| a.len() == 2),
        "patch_header",
    )?;
    let mut pages = vec![json!([
        KEY,
        "scope",
        [[133, 132], [134, 132]],
        [WARM, PAIRS, 64],
        "rebind_only_includes_selector",
        "prepared_prior_fresh_revision",
        "exclude_input_agent_stack_RSS_task",
        "phase_program",
        program.is_some()
    ])];
    let mut decisions = vec![];
    for (i, part) in PARTS.into_iter().enumerate() {
        let (digest, proof) = verify(i)?;
        let id = program::identity(i)?;
        let block = &raw[1][i];
        check(
            block.as_array().is_some_and(|v| v.len() == 3)
                && block[0] == digest
                && block[1] == json!([WARM, PAIRS, 64])
                && program.is_none_or(|p| p[1][i][0] == *id),
            "patch_binding",
        )?;
        let pairs: Vec<Row> = serde_json::from_value(block[2].clone())?;
        let minimum = 64 + 2 * id[3][1].as_u64().ok_or("patch_size")?;
        check(
            pairs.len() == PAIRS
                && pairs.iter().all(|r| {
                    [3, 5]
                        .into_iter()
                        .all(|j| r[j] == pairs[0][j] && r[j] >= minimum)
                }),
            "patch_samples",
        )?;
        let m = choice::assess(&pairs).ok_or("patch_order")?;
        pages.push(json!([KEY, part, "edit_equivalence_only", proof]));
        pages.push(json!([
            KEY,
            part,
            "same_program",
            digest[0],
            id[4],
            id[5],
            id[7],
            id[8]
        ]));
        for (j, metric) in ["ns", "heap_B"].into_iter().enumerate() {
            pages.push(json!([
                KEY,
                part,
                metric,
                m["baseline"][j],
                m["candidate"][j],
                m["ratio_milli"][j]
            ]));
        }
        pages.push(json!([KEY, part, "eligible", m["eligible"], m["reasons"]]));
        decisions.push(m);
    }
    pages.push(json!([
        KEY,
        "route",
        route(134, "phase_read_min", &decisions)
    ]));
    Ok(pages)
}

pub(in crate::native) fn probe() -> Result<Value> {
    super::super::super::rules::prove()?;
    let [raw, direct] = collect(&path("ZYME_HEAP")?)?;
    let pages = replay(&raw, &raw[2], None)?;
    let extra = refresh::replay(&direct, &raw, &pages)?;
    Ok(
        json!({"refresh":direct,"refresh_pages":extra,"pages":pages,"raw":raw,"authority":[],"dispatch":false,"retry":false,"promote":false}),
    )
}

pub(crate) fn rebind(g: &crate::Graph, args: &[Value]) -> Option<Vec<Value>> {
    let (key, path, rev, cap) = match args {
        [id, row, rev, cap] => (KEY, json!([id.as_u64()?, row.as_u64()?]), rev, cap),
        [path, rev, cap] if matches!(path.as_array()?.as_slice(), [_, _] | [_, _, _]) => {
            (refresh::KEY, path.clone(), rev, cap)
        }
        _ => return None,
    };
    let id = u32::try_from(path[0].as_u64()?).ok()?;
    let row = path[1].as_u64()?;
    let rev = rev.as_str()?;
    let cap = cap.as_u64()?;
    if id == 0
        || row >= 32
        || path.get(2).is_some_and(|slot| slot != 4)
        || rev.len() != 64
        || !rev.bytes().all(|c| matches!(c,b'0'..=b'9'|b'a'..=b'f'))
        || !(1..=1048576).contains(&cap)
    {
        return None;
    }
    let ledger = g.ledger.as_ref()?.as_array()?;
    let source = ledger.first()?;
    if source[0] != "source" || source[1][0] != g.review.as_ref()?.source {
        return None;
    }
    let mut decision = reviewed(ledger, KEY, 134, "phase_read_min")?;
    let fallback = if decision == "validated" {
        "phase_read_patch"
    } else {
        "phase_read_min"
    };
    let mut task = fallback;
    if key == refresh::KEY {
        decision = reviewed(ledger, key, 139, fallback)?;
        if decision == "validated" {
            task = key;
        }
    }
    let r = json!({"2":path});
    let params = if task == "phase_read_patch" {
        json!([r, [], rev, cap])
    } else {
        json!([r, rev, cap])
    };
    let call = json!({"call":"task","args":["scoped",task,params,[[0,path]]]});
    Some(vec![
        source.clone(),
        json!([
            key,
            "rebind",
            decision,
            call,
            usize::from(task == "phase_read_min")
        ]),
    ])
}

fn reviewed(ledger: &[Value], key: &str, op: u64, fallback: &str) -> Option<&'static str> {
    let mut items = ledger.iter().filter(|v| v[0] == key);
    let mut entries = [ledger.first()?; 12];
    for slot in &mut entries {
        *slot = items.next()?;
    }
    if items.next().is_some() {
        return None;
    }
    if entries[0][1] != "scope" || entries[0][8] != true {
        return None;
    }
    let first = entries[5][3].as_bool()?;
    let second = entries[10][3].as_bool()?;
    let decision = super::super::outcome(first, second);
    let selected = decision == "validated";
    let route = &entries[11][2];
    if entries[5][1] != "train"
        || entries[10][1] != "holdout"
        || entries[5][2] != "eligible"
        || entries[10][2] != "eligible"
        || entries[11][1] != "route"
        || route["decision"] != decision
        || route["fallback"] != fallback
        || route["selected"] != json!(selected.then_some(op))
        || route["dispatch"] != false
        || route["promote"] != false
        || route["retry"] != false
        || route["authority"] != json!([])
    {
        return None;
    }
    Some(decision)
}
