use super::*;
use wtn_zyme::readback::{Op, REFERENCE, Reply, Session, parse, render};
#[path = "../../tests/original/readback.rs"]
mod host;
use host::{Engine as Access, Masks, Memo, Original, Scan};
#[path = "credit.rs"]
mod credit;

const NAMES: [&str; 4] = ["wtn", "memo", "masks", "window"];
const SAMPLES: usize = 32;
const EMPTY: Reply = Reply {
    code: 0,
    revision: 0,
    links: 0,
    fix: None,
};
const MODEL: &str = "proof/readback/Status.lean";

fn section<'a>(s: &'a str, from: &str, to: &str) -> Result<&'a str> {
    let start = s.find(from).ok_or("credit_source")?;
    let rest = &s[start..];
    Ok(&rest[..rest.find(to).ok_or("credit_source")?])
}

fn sources(base: &Path) -> Result<Value> {
    let dir = base.join("credit");
    if fs::read_to_string(base.join("wtn-revision"))?.trim_end() != REFERENCE {
        return Err("credit_revision".into());
    }
    let raw = fs::read_to_string(dir.join("readback.rs"))?;
    let notes = [
        section(&raw, "type Slot =", "struct Frozen {")?,
        section(&raw, "struct Record {", "fn rule()")?,
        section(&raw, "impl Record {", "\npub(crate) fn isolated()")?,
    ]
    .concat();
    let host = include_str!("../../tests/original/readback.rs");
    let guard = section(
        &notes,
        "        let mark = checkpoint?;",
        "        let mut state = ",
    )?;
    let effects = fs::read_to_string(dir.join("effects.rs"))?;
    if notes != include_str!("../../tests/original/notes.rs")
        || !host.contains(guard)
        || !effects.lines().any(|s| s == "const MAX_SLOTS: usize = 64;")
        || wtn_zyme::readback::SLOTS != 64
    {
        return Err("credit_reference".into());
    }
    let mut pinned = vec![
        json!(["readback.rs", sha(raw.as_bytes())]),
        json!(["effects.rs", sha(effects.as_bytes())]),
    ];
    for (path, bytes) in [
        (
            "review.rs",
            include_bytes!("../../tests/original/review.rs").as_slice(),
        ),
        (
            "review_rule.rs",
            include_bytes!("../../tests/original/review_rule.rs").as_slice(),
        ),
    ] {
        if fs::read(dir.join(path))? != bytes {
            return Err("review_reference".into());
        }
        pinned.push(json!([path, sha(bytes)]));
    }
    Ok(json!([REFERENCE, pinned]))
}

fn evidence_for(base: &Path, fresh: Option<&Path>) -> Result<Value> {
    let (_, count, pin) = wtn_zyme::blood_scopes()
        .find(|g| g.0 == "readback")
        .ok_or("receipt_group")?;
    let model = sha(include_bytes!("../../proof/readback/Status.lean"));
    if !wtn_zyme::blood_sources().any(|m| m == (MODEL, model.as_str()))
        || digest(Path::new(MODEL))? != model
    {
        return Err("receipt_model".into());
    }
    if let Some(dir) = fresh {
        let r = evidence::index(dir, pin)?;
        if r["sources"] != json!([[MODEL, model]])
            || r["scope"] != "readback"
            || roots(&r)?.len() != count
        {
            return Err("receipt_scope".into());
        }
    }
    Ok(
        json!({"kernel":KERNEL,"index":pin,"roots":count,"model":[MODEL,model],"wtn":sources(base)?,
        "compiler":[sha(include_bytes!("../../src/readback.rs")),sha(include_bytes!("../../src/readback/log.rs")),
            sha(include_bytes!("../../src/kernel/projector.rs"))],
        "measurement":[sha(include_bytes!("../../tests/original/readback.rs")),sha(include_bytes!("receipts.rs")),
            sha(include_bytes!("selection.rs")),sha(include_bytes!("../../perf/src/meter.rs"))]}),
    )
}

fn execute<E: Access>(ops: &[Op], out: &mut [Reply]) {
    let mut engine = Original::<E>::new();
    for (dst, &op) in out.iter_mut().zip(ops) {
        *dst = engine.step(op);
    }
}

fn batch(arm: usize, ops: &[Op], out: &mut [Reply]) {
    for buf in out.chunks_exact_mut(ops.len()) {
        match arm {
            0 => execute::<Scan>(black_box(ops), buf),
            1 => execute::<Memo>(black_box(ops), buf),
            2 => execute::<Masks>(black_box(ops), buf),
            3 => Original::<Scan>::new().batch(black_box(ops), buf),
            _ => unreachable!(),
        }
        black_box(buf);
    }
}

fn equivalent(ops: &[Op]) -> Result<Vec<Reply>> {
    let mut pure = Session::default();
    let want = ops.iter().map(|&op| pure.step(op)).collect::<Vec<_>>();
    let mut out = vec![EMPTY; ops.len()];
    for i in 0..NAMES.len() {
        out.fill(EMPTY);
        batch(i, ops, &mut out);
        if out != want {
            return Err("receipt_step".into());
        }
    }
    Ok(want)
}

fn measure(ops: &[Op], want: &[Reply]) -> Result<[Series; NAMES.len()]> {
    let mut out = vec![EMPTY; ops.len() * SAMPLES];
    sample_series(|arm| {
        out.fill(EMPTY);
        let base = meter::reset();
        let clock = Instant::now();
        batch(arm, ops, &mut out);
        let ns = clock.elapsed().as_nanos().try_into()?;
        let peak = meter::peak(base);
        if meter::reset() != base || !out.chunks_exact(ops.len()).all(|w| w == want) {
            return Err("receipt_replay".into());
        }
        Ok((ns, peak))
    })
}

fn case(name: &str, raw: &Value, pin: Option<&Value>) -> Result<Value> {
    let ops = parse(raw).map_err(|_| "receipt_script")?;
    let want = equivalent(&ops)?;
    let (arm, rows) = against_reference(&measure(&ops, &want)?, NAMES)?;
    let mut got = vec![EMPTY; ops.len()];
    batch(arm, &ops, &mut got);
    if got != want {
        return Err("receipt_selection".into());
    }
    let answer = render(&got).map_err(|_| "receipt_render")?;
    let input = sha(&serde_json::to_vec(raw)?);
    if let Some(index) = pin {
        let output = sha(&serde_json::to_vec(&answer)?);
        return Ok(
            json!({"engine":NAMES[arm],"catalog":index,"input":input,"output":output,"last":answer["last"],
            "holds":[rows[1]["hold"],rows[2]["hold"],rows[3]["hold"]],"p95_1000x":rows[arm]["p95_1000x"],"memory_1000x":null,
            "sim":true,"retry":false,"dispatch":false,"promote":false,"authority":[]}),
        );
    }
    Ok(
        json!({"case":name,"steps":ops.len(),"reads":ops.iter().filter(|o|matches!(o,Op::Read(_))).count(),
        "observations":ops.iter().filter(|o|matches!(o,Op::Observe(_))).count(),
        "input":input,"output":answer,"equivalent":true,"executed":NAMES[arm],"rows":rows}),
    )
}

fn dense(close: u64) -> Value {
    let mut ops = vec![json!([0, 1, 0])];
    ops.extend((2..=32).map(|i| json!([2, i, 1])));
    ops.extend([json!([4, 1]), json!([5, 2])]);
    ops.extend((2..=close).map(|i| json!([3, i + 31, 1, i, 3])));
    ops.extend((close + 32..=64).map(|i| json!([1, i, 1])));
    ops.push(json!([6, 0, 1]));
    ops.resize(256, json!([7, 0]));
    Value::Array(ops)
}

fn lost_ack() -> Value {
    let mut ops = vec![
        json!([0, 1, 0]),
        json!([2, 2, 1]),
        json!([4, 1]),
        json!([5, 2]),
        json!([3, 3, 1, 2, 3]),
    ];
    ops.extend((4..=64).map(|i| json!([1, i, 1])));
    ops.extend([
        json!([4, 3]),
        json!([5, 4]),
        json!([6, 63, 1]),
        json!([8, 3, 3, 1, 2, 3]),
        json!([8, 3, 3, 1, 2, 5]),
        json!([8, 2, 2, 1, 1]),
    ]);
    for i in 4..=64 {
        ops.extend([
            json!([8, 1, i, 1, 3]),
            json!([8, 1, i, 0, 3]),
            json!([8, 1, i + 61, 1, 3]),
        ]);
    }
    ops.push(json!([7, 63]));
    Value::Array(ops)
}

fn workloads() -> [(&'static str, Value); 6] {
    let mut updates = vec![];
    let mut spread = vec![];
    for i in 1..=64 {
        let k = i % 4;
        updates.extend([
            json!([0, i, 0]),
            json!([7, k]),
            json!([6, k, i]),
            json!([7, k]),
        ]);
    }
    for i in 1..=32 {
        spread.extend([json!([0, i, 0]), json!([2, i + 32, i])]);
    }
    for i in 0..96 {
        let id = (13 * i) % 32 + 1;
        spread.extend([json!([6, 0, id]), json!([7, 0])]);
    }
    [
        ("short", json!([[0, 1, 0], [6, 0, 1], [7, 0]])),
        ("resolved", dense(32)),
        ("last_open", dense(31)),
        ("distinct", Value::Array(spread)),
        ("stale", Value::Array(updates)),
        ("lost_ack", lost_ack()),
    ]
}

pub(super) fn suite(base: &Path, fresh: Option<&Path>) -> Result<Value> {
    let proof = evidence_for(base, fresh)?;
    let history = match fresh {
        Some(path) => credit::check(base, Some(&path.with_file_name("credit")))?,
        None => Value::Null,
    };
    let cases = workloads()
        .into_iter()
        .map(|(k, v)| case(k, &v, None))
        .collect::<Result<Vec<_>>>()?;
    Ok(
        json!({"v":1,"scope":"synthetic_approved_history_including_setup","proof":proof,
        "input_proof":if fresh.is_some(){"portfolio"}else{"catalog"},"history":history,
        "inline_B":[size_of::<Original<Scan>>(),size_of::<Original<Memo>>(),size_of::<Original<Masks>>(),size_of::<Original<Scan>>()],
        "pairs":PAIRS,"blocks":BLOCKS,"replays_per_sample":SAMPLES,"limit_bp":300,"cases":cases,
        "platform":[env::consts::OS,env::consts::ARCH],"image":digest(&env::current_exe()?)?,
        "rss":null,"memory_1000x":null,"current":null,"retry":false,
        "dispatch":false,"promote":false,"authority":[]}),
    )
}

pub(crate) fn run(base: &Path, mode: &str) -> Result<Value> {
    if mode == "history" {
        return credit::check(base, None);
    }
    if cfg!(debug_assertions) {
        return Err("receipt_release".into());
    }
    match mode {
        "suite" => suite(base, None),
        "one" => {
            let mut bytes = Vec::new();
            io::stdin().take(16385).read_to_end(&mut bytes)?;
            if bytes.len() > 16384 {
                return Err("receipt_limit".into());
            }
            let msg: Value = serde_json::from_slice(&bytes)?;
            let [name, ops] = msg.as_array().ok_or("receipt_request")?.as_slice() else {
                return Err("receipt_request".into());
            };
            if name != "receipt_log" {
                return Err("receipt_task".into());
            }
            let evidence = evidence_for(base, None)?;
            case("input", ops, Some(&evidence["index"]))
        }
        _ => Err("mode".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn every_prefix_matches_before_timing() {
        for ((name, v), last) in workloads().into_iter().zip(*b"nroonr") {
            let ops = parse(&v).unwrap();
            let replies = equivalent(&ops).unwrap();
            assert_eq!(replies.last().unwrap().code, last);
            if name == "lost_ack" {
                assert_eq!(replies.len(), 256);
                assert_eq!(
                    replies[69..255]
                        .iter()
                        .map(|v| char::from(v.code))
                        .collect::<String>(),
                    format!("ece{}", "ec?".repeat(61))
                );
                assert_eq!(replies.last().unwrap().revision, 5);
            }
            if last == b'r' {
                assert_eq!(replies.last().unwrap().links, 64);
            }
        }
    }
}
