use super::*;
use corpus::Unit;

pub(super) const KEY: &str = "event_program";
pub(crate) const FILE: &str = "wtn-zyme/source/src/native/duel/phase/events/program.rs";
pub(crate) const PROOF: (&str, &[u8]) = (
    "proof/ledger/event_program.smt2",
    include_bytes!("../../../../../../proof/ledger/event_program.smt2"),
);
pub(crate) const LINKS: [(&str, &str); 3] = [
    ("wtn-zyme#commit_window_program", FILE),
    ("wtn-zyme#wtn_commit_window_program", FILE),
    ("wtn-zyme#event_program_costs", FILE),
];
pub(crate) const PATHS: [&str; 6] = [
    PROOF.0,
    "src/book/phase/batch/runs/directory.rs",
    "bridge/src/native/matched/phase/events/tests/program.rs",
    "src/agent/context/calls/policy/tranche/phase/program.rs",
    "tests/capabilities/phase/commit.rs",
    "source/src/native/duel/phase/events/program.rs",
];
fn header() -> Value {
    json!([
        hash(PROOF.1),
        hash(include_bytes!("program.rs")),
        hash(include_bytes!(
            "../../../../../../src/book/phase/batch/runs/directory.rs"
        )),
        hash(include_bytes!(
            "../../../../../../src/book/phase/batch/runs/cursor.rs"
        )),
        hash(include_bytes!(
            "../../../../../../src/book/fused/history/resume.rs"
        )),
        hash(include_bytes!(
            "../../../../../../src/book/fused/history.rs"
        )),
        hash(include_bytes!("../../../../../../src/book/fused.rs")),
        hash(&serde_json::to_vec(&windows::header()).unwrap())
    ])
}

pub(super) struct Pair {
    pub legacy: Unit,
    pub compact: Option<Unit>,
}

pub(super) fn log() -> windows::Log {
    windows::Log {
        program: Some(vec![]),
        ..Default::default()
    }
}

fn equivalent(a: &Unit, b: &Unit) -> Result<()> {
    check(
        a.frame[0] == 128
            && b.frame[0] == 131
            && a.frame.len() > b.frame.len()
            && a.ticket[2] != b.ticket[2]
            && a.words[1] != b.words[1]
            && a.words[0] == b.words[0]
            && a.words[2..] == b.words[2..]
            && a.statements == b.statements
            && a.queries == b.queries
            && a.shape == b.shape
            && a.read[3][1] == b.read[3][1]
            && a.read[3][3] == b.read[3][3]
            && b.read[2] == b.ticket[2]
            && b.read[3][1] == b.shape[0]
            && b.read[5] == false,
        "program_payload",
    )
}

pub(super) fn alternative(
    trace: &mut Vec<Value>,
    src: &Value,
    seed: &[u8],
    i: usize,
    old: &Unit,
) -> Result<Unit> {
    let b = Unit::select(src, seed, &Value::Null, Some(windows::control(i)), true)?;
    equivalent(old, &b)?;
    trace.push(json!([
        hash(&old.frame),
        hash(&b.frame),
        b.words,
        b.ticket[2],
        hash(&serde_json::to_vec(&b.read)?)
    ]));
    Ok(b)
}

pub(super) fn verify(
    zy: &Path,
    seed: &[u8],
    post: &[u8],
    ok: bool,
    u: &Unit,
    ack: &[u8],
    view: &[u8],
) -> Result<()> {
    let d = launch::fresh(seed)?;
    let result = launch::capture(u.command(zy, &d.0), &d.0, &u.frame, 16384)?;
    check(
        result.status.code() == Some(if ok { 0 } else { 1 })
            && result.stderr.is_empty()
            && result.stdout.strip_prefix(ack) == Some(view),
        "program_ack",
    )?;
    launch::image(&d.0, post)?;
    recovery::single(zy, &d.0, post, &u.ticket, ok)?;
    if ok {
        let frame = hex::decode(u.read[4].as_str().ok_or("program_read")?)?;
        let mut cmd = Command::new(zy);
        cmd.arg("120")
            .arg(&d.0)
            .arg(u.ticket[2].as_str().ok_or("program_key")?)
            .arg(hash(post))
            .arg(post.len().to_string())
            .arg(view.len().to_string())
            .arg("1")
            .args(&u.words[7..10]);
        let result = launch::capture(cmd, &d.0, &frame, 8192)?;
        check(
            result.status.success() && result.stderr.is_empty() && result.stdout == view,
            "program_recover",
        )?;
    }
    launch::image(&d.0, post)
}

fn evidence(log: &windows::Log) -> Result<Value> {
    let trace = log.program.as_ref().ok_or("program_empty")?;
    check(
        !trace.is_empty() && trace.len() == log.trace.len(),
        "program_cases",
    )?;
    Ok(json!([
        trace.len(),
        hash(&serde_json::to_vec(trace)?),
        windows::binding(&log.trace)?
    ]))
}

fn cases(i: usize) -> Result<[Episode; 2]> {
    let spec = Some(windows::TRIALS[i]);
    let a = Episode::load(i, spec)?;
    let b = Episode::variant(i, spec, true)?;
    equivalent(&a.unit, &b.unit)?;
    check(
        a.id != b.id
            && a.seed == b.seed
            && a.task.batch == b.task.batch
            && a.task.ack == b.task.ack
            && a.task.answers == b.task.answers
            && a.task.reads == b.task.reads,
        "program_subject",
    )?;
    Ok([a, b])
}

pub(super) fn dual(wt: &Path, zy: &Path, meter: &Path, log: &windows::Log) -> Result<[Value; 2]> {
    let (mut legacy, mut compact) = (vec![], vec![]);
    for i in 0..2 {
        let [a, b] = cases(i)?;
        let (mut left, mut right) = (vec![], vec![]);
        for j in 0..WARM + PAIRS {
            let order = (j + WARM) % 2;
            let original = || launch::original(wt, &a.seed, &a.task);
            let (w, x, y) = if order == 0 {
                (original()?, a.run(zy, meter)?, b.run(zy, meter)?)
            } else {
                let y = b.run(zy, meter)?;
                let x = a.run(zy, meter)?;
                (original()?, x, y)
            };
            if j >= WARM {
                left.push((j - WARM, order, [w[0], w[1], x]));
                right.push((j - WARM, order, [w[0], w[1], y]));
            }
        }
        legacy.push(json!([a.id, a.unit.msr, left]));
        compact.push(json!([b.id, b.unit.msr, right]));
    }
    Ok([
        json!([windows::header(), windows::binding(&log.trace)?, legacy]),
        json!([header(), evidence(log)?, compact]),
    ])
}

fn contrast(base: &Value, raw: &Value) -> Result<Vec<Row>> {
    let a: Vec<Sample> = serde_json::from_value(base.clone())?;
    let b: Vec<Sample> = serde_json::from_value(raw.clone())?;
    check(a.len() == PAIRS && b.len() == PAIRS, "program_pairs")?;
    a.into_iter()
        .zip(b)
        .map(|((i, k, [p, q, x]), (j, l, [u, v, y]))| {
            check((i, k, p, q) == (j, l, u, v), "program_shared_wtn")?;
            Ok([i as u64, k as u64, x[0], x[1], y[0], y[1]])
        })
        .collect()
}

pub(in crate::native) fn stable(m: &Value) -> Option<bool> {
    Some(
        m["reasons"]
            .as_array()?
            .iter()
            .all(|v| v == "no_drop_gt_3pct"),
    )
}

pub(super) fn replay(
    base: &Value,
    v: &Value,
    log: &windows::Log,
    control: &Value,
) -> Result<Vec<Value>> {
    check(
        v.as_array().is_some_and(|r| r.len() == 3)
            && v[0] == header()
            && v[1] == evidence(log)?
            && v[1][0] == control[0]
            && v[1][2] == base[1]
            && v[2].as_array().is_some_and(|r| r.len() == 2),
        "program_header",
    )?;
    let mut out = vec![
        json!([
            KEY,
            "scope",
            "wtn.add+snapshot",
            "before_submission_only",
            "shared_WTN",
            128,
            131,
            PAIRS,
            WARM,
            choice::LIMIT_BP
        ]),
        json!([KEY, "control", control, v[1], PROOF.0, v[0][0]]),
        json!([
            KEY,
            "fields",
            ["frame_B", "prepare_ns", "selector_B", "read120_B"],
            ["writes", "positions", "lookups", "reply_B"]
        ]),
    ];
    let mut stages = vec![];
    for (i, part) in PARTS.into_iter().enumerate() {
        let [a, b] = cases(i)?;
        let x = &base[2][i];
        let y = &v[2][i];
        check(
            x[0] == a.id
                && y[0] == b.id
                && y.as_array().is_some_and(|r| r.len() == 3)
                && y[1].as_u64().is_some_and(|n| n > 0),
            "program_case",
        )?;
        let delta = contrast(&x[2], &y[2])?;
        let m = choice::assess(&delta).ok_or("program_128")?;
        let mut joint = choice::assess(&aggregate(&y[2])?).ok_or("program_WTN")?;
        let stable = stable(&m).ok_or("program_reasons")?;
        joint["eligible"] = json!(stable && joint["eligible"] == true);
        let sizes = |u: &Unit, r: &Value| {
            json!([
                u.frame.len(),
                r[1],
                u.frame.len() - 4 - u.statements.len(),
                u.read[3][4]
            ])
        };
        out.push(json!([
            KEY,
            part,
            "binding",
            a.id,
            b.id,
            hash(&b.task.ack),
            hash(&b.task.answers),
            hash(&b.task.batch)
        ]));
        out.push(json!([
            KEY,
            part,
            "wire",
            sizes(&a.unit, x),
            sizes(&b.unit, y),
            [
                b.unit.writes,
                b.unit.shape[0],
                b.unit.shape[1],
                b.task.ack.len() + b.task.answers.len()
            ]
        ]));
        for (arm, stats) in [("WTN", &joint), ("128", &m)] {
            for j in 0..2 {
                out.push(json!([
                    KEY,
                    part,
                    arm,
                    stats["metrics"][j],
                    stats["baseline"][j],
                    stats["candidate"][j],
                    stats["ratio_milli"][j]
                ]));
            }
        }
        out.push(json!([
            KEY,
            part,
            "pairs",
            format!("/ledger/raw/phase/3/8/2/{i}/2"),
            joint["eligible"],
            joint["reasons"],
            m["reasons"]
        ]));
        stages.push(joint);
    }
    out.push(json!([
        KEY,
        "route",
        route(131, "wtn.add+snapshot", &stages),
        "also_require_no_loss_vs_128",
        "read_117_then_120_no_resubmit"
    ]));
    Ok(out)
}

pub(in crate::native) fn probe() -> Result<Value> {
    super::super::super::rules::prove()?;
    let (wt, zy, meter) = (path("WTN")?, path("ZYME_BRIDGE")?, path("ZYME_METER")?);
    let mut log = log();
    let (control, _) = corpus::exercise(Some((&wt, &zy)), Some(&mut log))?;
    let [base, raw] = dual(&wt, &zy, &meter, &log)?;
    let prior = windows::replay(&base, &log.trace, &control)?;
    Ok(
        json!({"base":base,"prior":prior,"pages":replay(&base,&raw,&log,&control)?,"raw":raw,"control":control,"authority":[],"dispatch":false,"promote":false,"retry":false}),
    )
}

#[test]
fn changed_wtn_substep_or_guard_and_noisy_samples_are_not_promotable() -> Result<()> {
    let mut log = log();
    let (control, _) = corpus::exercise(None, Some(&mut log))?;
    let samples = |t| {
        (0..PAIRS)
            .map(|j| (j, j % 2, [[3000u64, 8000], [2000, 8000], [t, 3000]]))
            .collect::<Vec<Sample>>()
    };
    let mut x = vec![];
    let mut y = vec![];
    for i in 0..2 {
        let [a, b] = cases(i)?;
        x.push(json!([a.id, 1, samples(200)]));
        y.push(json!([b.id, 1, samples(100)]));
    }
    let base = json!([windows::header(), windows::binding(&log.trace)?, x]);
    let v = json!([header(), evidence(&log)?, y]);
    let choose = |r: &Value| -> Result<Value> {
        Ok(replay(&base, r, &log, &control)?.pop().unwrap()[2].clone())
    };
    assert_eq!(choose(&v)?["selected"], 131);
    for ptr in [
        "/0/2",
        "/1/1",
        "/2/0/0",
        "/2/1/1",
        "/2/0/2/0/2/0/0",
        "/2/1/2/1/2/1/1",
    ] {
        let mut bad = v.clone();
        *bad.pointer_mut(ptr).unwrap() = json!(0);
        assert!(choose(&bad).is_err());
    }
    let mut shifted = v.clone();
    shifted[2][1][2][0][2][0][0] = json!(3001);
    shifted[2][1][2][0][2][1][0] = json!(1999);
    assert!(choose(&shifted).is_err());
    for cost in [json!([201, 3000]), json!([100, 3001])] {
        let mut noisy = v.clone();
        noisy[2][1][2][1][2][2] = cost;
        let route = choose(&noisy)?;
        assert!(route["selected"].is_null());
        assert_eq!(route["retry"], false);
        assert_eq!(route["decision"], "holdout");
    }
    Ok(())
}
