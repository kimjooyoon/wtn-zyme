use super::*;
use wtn_zyme::book::phase::{
    batch::{Batch, seal},
    sweep::MAX_REPLY,
};

pub(crate) const KEY: &str = "phase_batch";
pub(crate) const FILE: &str = "wtn-zyme/source/src/native/duel/phase/sweep/batch.rs";
pub(crate) const PROOF: (&str, &[u8]) = (
    "proof/ledger/phase_batch.smt2",
    include_bytes!("../../../../../../proof/ledger/phase_batch.smt2"),
);
pub(crate) const PATHS: [&str; 6] = [
    PROOF.0,
    "src/book/phase/batch.rs",
    "src/book/phase/batch/evaluate.rs",
    "src/book/phase/batch/tests.rs",
    "src/agent/context/calls/policy/tranche/phase/batch.rs",
    "tests/capabilities/phase/batch.rs",
];
pub(super) const CONTROL: [[i32; 4]; 5] = [
    [7, 3, 0, 1],
    [0, 9, 0, 2],
    [6, 2, -2, 4],
    [3, 1, 0, 1],
    [2, 7, 0, 1],
];

pub(super) fn spec(index: usize) -> Result<&'static [[i32; 4]]> {
    match index {
        0 => Ok(&[
            [61440, 4096, 0, 1],
            [0, 2048, 64, 33],
            [2048, 1024, 0, 8],
            [8192, 4096, -256, 17],
            [8192, 4096, 0, 1],
        ]),
        1 => Ok(&[
            [0, 32768, 64, 129],
            [32768, 32768, -95, 257],
            [61440, 4096, -512, 121],
            [123, 8192, 0, 6],
        ]),
        _ => Err("phase_batch_case".into()),
    }
}

pub(in crate::native::duel::phase) fn header() -> Value {
    json!([
        hash(PROOF.1),
        hash(include_bytes!("../../../../../../src/book/phase/batch.rs")),
        hash(include_bytes!(
            "../../../../../../src/book/phase/batch/evaluate.rs"
        )),
        hash(include_bytes!(
            "../../../../../../bridge/src/native/matched/phase/sweep.rs"
        )),
        hash(include_bytes!(
            "../../../../../../source/examples/zyme-meter.rs"
        )),
        hash(include_bytes!("../sweep.rs")),
        hash(include_bytes!("batch.rs")),
        hash(&serde_json::to_vec(&super::header()).unwrap())
    ])
}

fn intervals(request: &[[i32; 4]]) -> impl Iterator<Item = (usize, usize)> + '_ {
    request.iter().flat_map(|&[start, width, step, n]| {
        (0..n).map(move |i| {
            let from = (start + step * i) as usize;
            (from, from + width as usize)
        })
    })
}

pub(in crate::native::duel::phase) fn cost(runs: &[[i32; 4]]) -> [usize; 5] {
    let rows: Vec<_> = intervals(runs).collect();
    let points = rows
        .iter()
        .flat_map(|&(a, b)| [a, b])
        .collect::<std::collections::BTreeSet<_>>();
    let words = |a: usize, b: usize| (b - 1) / 64 - a / 64 + 1;
    let direct = rows.iter().map(|&(a, b)| words(a, b)).sum::<usize>();
    let positions = rows.iter().map(|&(a, b)| b - a).sum();
    let mut segmented = 0;
    let mut union = 0;
    let mut segments = 0;
    for (&lo, &hi) in points.iter().zip(points.iter().skip(1)) {
        if rows.iter().any(|&(a, b)| a <= lo && hi <= b) {
            segmented += words(lo, hi);
            union += hi - lo;
            segments += 1;
        }
    }
    [direct, direct.min(segmented), positions, union, segments]
}

pub(super) fn compile(data: &[u8], runs: &[[i32; 4]]) -> Result<(Value, Vec<u8>, u64)> {
    let pin = hash(data);
    let q = json!([64, 127, pin, runs, MAX_REPLY]);
    let mut agent = wtn_zyme::Agent::open(None).map_err(|_| "batch_agent")?;
    let start = std::time::Instant::now();
    let compiled = agent.request(&q).map_err(|_| "batch_compile")?;
    let ns = u64::try_from(start.elapsed().as_nanos())?;
    let bytes = hex::decode(compiled[5].as_str().ok_or("batch_frame")?)?;
    let tag = seal(&bytes);
    let p = Batch::open(&bytes, &tag).map_err(|_| "batch_open")?;
    let n = intervals(runs).count();
    let prices = cost(runs);
    check(
        compiled
            == json!([
                64,
                127,
                [n, p.bounds(), prices, MAX_REPLY],
                38 + 4 * n,
                hex::encode(tag),
                hex::encode(&bytes),
                false
            ])
            && hex::encode(p.revision()) == pin
            && p.limit() == MAX_REPLY
            && p.cost() == prices
            && bytes[38..]
                .as_chunks::<4>()
                .0
                .iter()
                .zip(intervals(runs))
                .all(|(r, (lo, hi))| {
                    usize::from(u16::from_le_bytes([r[0], r[1]])) == lo
                        && usize::from(u16::from_le_bytes([r[2], r[3]])) == hi - lo
                }),
        "batch_reconstruction",
    )?;
    Ok((compiled, bytes, ns))
}

pub(super) fn identity(i: usize) -> Result<&'static Value> {
    static IDS: [std::sync::OnceLock<Value>; 2] = [const { std::sync::OnceLock::new() }; 2];
    let cell = IDS.get(i).ok_or("batch_case")?;
    if let Some(id) = cell.get() {
        return Ok(id);
    }
    let value = Input::mixed(i)?.identity;
    Ok(cell.get_or_init(|| value))
}

pub(super) fn control(
    wt: &Path,
    zy: &Path,
    dir: &Path,
    ledger: &[u8],
    day: u64,
    names: &[Option<&str>; 9],
) -> Result<()> {
    use std::fmt::Write;
    let (compiled, frame, _) = compile(ledger, &CONTROL)?;
    let mut reads = String::new();
    let mut expected = vec![];
    for (lo, hi) in intervals(&CONTROL) {
        reads.push_str("phase_counts");
        let mut counts = BTreeMap::new();
        for i in lo..hi {
            write!(reads, " c{i}")?;
            *counts
                .entry(names.get(i).copied().flatten().unwrap_or("missing"))
                .or_insert(0) += 1;
        }
        reads.push('\n');
        serde_json::to_writer(&mut expected, &json!({"counts":counts,"day":day}))?;
        expected.push(10);
    }
    let original = launch::run(wt, 1, dir, reads.as_bytes(), expected.len())?;
    check(
        original.status.success() && original.stderr.is_empty() && original.stdout == expected,
        "batch_wtn",
    )?;
    ingest::control(zy, dir, ledger, reads.as_bytes(), &expected)?;
    let (program, packed, _) = program::compile(ledger, &CONTROL, &frame)?;
    for (op, compiled, frame) in [("127", compiled, frame), ("130", program, packed)] {
        let mut cmd = Command::new(zy);
        cmd.arg(op)
            .arg(dir)
            .arg(compiled[4].as_str().ok_or("batch_auth")?)
            .args(["0", "9", "37", "1048576"]);
        let z = launch::capture(cmd, dir, &frame, expected.len())?;
        check(
            z.status.success() && z.stderr.is_empty() && z.stdout == expected,
            "batch_host",
        )?;
    }
    Ok(())
}

pub(in crate::native) fn probe() -> Result<Value> {
    super::super::super::rules::prove()?;
    let (wt, zy, meter) = (path("WTN")?, path("ZYME_BRIDGE")?, path("ZYME_METER")?);
    let history = lifecycle::verify(Some((&wt, &zy)))?;
    let raw = series(&wt, &zy, &meter, true)?;
    let pages = verify(&raw, &history, true)?;
    Ok(
        json!({"pages":pages,"raw":raw,"history":history,"authority":[],"dispatch":false,"retry":false,"promote":false}),
    )
}

#[test]
fn raw_pairs_are_bound_to_their_partition_model_and_order() -> Result<()> {
    let history = lifecycle::verify(None)?;
    let rows: Vec<_> = (0..PAIRS)
        .map(|j| [j, j % 2, 4_000_000, 8_000_000, 4000, 8000])
        .collect();
    let data = json!([header(), [[identity(0)?, 1, rows], [identity(1)?, 1, rows]]]);
    let route = |v: &Value| -> Result<Value> {
        Ok(verify(v, &history, true)?.pop().ok_or("batch_route")?[2].clone())
    };
    assert!(replay(&data, &history).is_err());
    assert_eq!(route(&data)?["selected"], 127);
    for pointer in [
        "/0/0",
        "/0/2",
        "/1/0/0/2/3",
        "/1/0/0/0/2/1",
        "/1/0/0/3/1",
        "/1/1/0/5",
        "/1/1/0/7",
        "/1/1/0/8",
        "/1/1/1",
        "/1/1/2/29/1",
    ] {
        let mut bad = data.clone();
        *bad.pointer_mut(pointer).ok_or("batch_pointer")? = 0.into();
        assert!(route(&bad).is_err(), "{pointer}");
    }
    let mut noisy = data;
    noisy[1][1][2][30][4] = 4121.into();
    let r = route(&noisy)?;
    assert_eq!(r["decision"], "holdout");
    assert_eq!(r["selected"], Value::Null);
    for k in [
        "retry",
        "promote",
        "dispatch",
        "speed_1000x",
        "memory_1000x",
    ] {
        assert_eq!(r[k], false)
    }
    Ok(())
}
