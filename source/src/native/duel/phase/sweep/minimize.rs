use super::*;

const PIPE: &str = "phase_pipeline";
const KEY: &str = "phase_minimize";
pub(crate) const FILE: &str = "wtn-zyme/source/src/native/duel/phase/sweep/minimize.rs";
pub(crate) const PROOF: (&str, &[u8]) = (
    "proof/ledger/phase_minimize.smt2",
    include_bytes!("../../../../../../proof/ledger/phase_minimize.smt2"),
);
pub(crate) const PATHS: [&str; 7] = [
    PROOF.0,
    "src/book/phase/batch/compact.rs",
    "src/book/phase/batch/compact/solver.rs",
    "src/book/phase/batch/compact/tests.rs",
    "src/agent/context/calls/policy/tranche/phase/minimize.rs",
    "tests/capabilities/phase/minimize.rs",
    "source/src/native/duel/phase/sweep/minimize.rs",
];

fn header() -> Value {
    json!([
        hash(PROOF.1),
        hash(include_bytes!("minimize.rs")),
        hash(include_bytes!("lowering.rs")),
        hash(include_bytes!(
            "../../../../../examples/zyme-heap/lowering.rs"
        )),
        hash(include_bytes!("../../../../../examples/zyme-heap.rs")),
        hash(include_bytes!("../../../../../../perf/src/meter.rs")),
        hash(include_bytes!(
            "../../../../../../src/book/phase/batch/compact.rs"
        )),
        hash(include_bytes!(
            "../../../../../../src/book/phase/batch/compact/solver.rs"
        )),
        hash(include_bytes!(
            "../../../../../../src/book/phase/batch/runs/directory.rs"
        )),
        hash(include_bytes!("../events/windows.rs")),
        hash(&serde_json::to_vec(&program::header()).unwrap())
    ])
}

fn query(i: usize) -> Result<Value> {
    let ranges: Vec<_> = batch::spec(i)?
        .iter()
        .flat_map(|&[a, w, d, n]| (0..n).map(move |k| [a + k * d, w]))
        .collect();
    Ok(json!([64, 130, program::identity(i)?[4], ranges, 1048576]))
}

fn sha(v: &Value) -> Result<String> {
    Ok(hash(&serde_json::to_vec(v)?))
}

fn identity(i: usize) -> Result<(Value, Value)> {
    let mut a = wtn_zyme::Agent::open(None).map_err(|_| "minimum_agent")?;
    let old = query(i)?;
    let expected = program::identity(i)?;
    let full = a.request(&old).map_err(|_| "minimum_old")?;
    let minimized = a
        .request(&json!([64, 133, old[3], 14337]))
        .map_err(|_| "minimum_133")?;
    let restored = a
        .request(&json!([64, 133, full, 14337]))
        .map_err(|_| "minimum_restore")?;
    let new = json!([64, 130, old[2], minimized[4], old[4]]);
    let compiled = a.request(&new).map_err(|_| "minimum_new")?;
    let pipe = json!([64, 132, old[2], minimized[4], old[4]]);
    check(
        a.request(&pipe).map_err(|_| "minimum_direct")? == compiled,
        "minimum_direct_replay",
    )?;
    check(
        full == compiled
            && full[4] == expected[5]
            && sha(&full)? == expected[8]
            && minimized[3] == restored[3]
            && minimized[4] == restored[4]
            && restored[2][0] == 130
            && minimized[2][0] == 0
            && minimized[5] == false
            && minimized[2][1] == old[3].as_array().ok_or("minimum_ranges")?.len()
            && minimized[2][2] == new[3].as_array().ok_or("minimum_groups")?.len()
            && minimized[2][3] == serde_json::to_vec(&old[3])?.len()
            && minimized[2][4] == serde_json::to_vec(&new[3])?.len()
            && serde_json::to_vec(&new[3])?.len() <= serde_json::to_vec(batch::spec(i)?)?.len(),
        "minimum_equivalence",
    )?;
    Ok((
        json!([sha(&old)?, sha(&new)?, expected[8], sha(&pipe)?]),
        minimized,
    ))
}

pub(in crate::native::duel) fn collect(heap: &Path) -> Result<Value> {
    lowering::measure(heap, "133", header(), |i| {
        Ok(serde_json::to_vec(&query(i)?)?)
    })
}

fn setup(node: &Value, answer: &Value) -> Result<[u64; 4]> {
    check(
        node.as_array().is_some_and(|a| a.len() == 2) && node[0] == sha(answer)?,
        "minimum_plan",
    )?;
    let mut samples: Vec<[u64; 2]> = serde_json::from_value(node[1].clone())?;
    check(
        samples.len() == PAIRS
            && samples
                .iter()
                .all(|r| r[0] > 0 && r[1] > 0 && r[1] == samples[0][1]),
        "minimum_setup",
    )?;
    samples.sort_unstable();
    Ok([
        samples[0][0],
        samples[PAIRS / 2][0],
        samples[PAIRS - 1][0],
        samples[0][1],
    ])
}

fn compare(
    pages: &mut Vec<Value>,
    key: &str,
    part: &str,
    node: &Value,
    minimum: u64,
) -> Result<(Vec<Row>, Value)> {
    let pairs: Vec<Row> = serde_json::from_value(node.clone())?;
    check(
        pairs.len() == PAIRS
            && pairs.iter().all(|r| {
                [3, 5]
                    .into_iter()
                    .all(|j| r[j] == pairs[0][j] && r[j] >= minimum)
            }),
        "minimum_samples",
    )?;
    let m = choice::assess(&pairs).ok_or("minimum_order")?;

    for (j, unit) in ["ns", "heap_B"].into_iter().enumerate() {
        pages.push(json!([
            key,
            part,
            unit,
            m["baseline"][j],
            m["candidate"][j],
            m["ratio_milli"][j]
        ]));
    }
    pages.push(json!([
        key,
        part,
        "eligible_reuse_only",
        m["eligible"],
        m["reasons"]
    ]));

    Ok((pairs, m))
}

pub(in crate::native::duel::phase) fn replay(
    raw: &Value,
    heap: &Value,
    program: Option<&Value>,
) -> Result<Vec<Value>> {
    check(
        raw.as_array().is_some_and(|v| v.len() == 3)
            && raw[0] == header()
            && raw[1].as_array().is_some_and(|v| v.len() == 2)
            && raw[2] == *heap
            && heap
                .as_str()
                .is_some_and(|s| s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit())),
        "minimum_header",
    )?;
    let mut pages = vec![json!([
        KEY,
        "scope",
        ["expanded_130", "minimum_130"],
        [WARM, PAIRS, 64],
        "exclude_input_agent_stack_RSS",
        "setup_133_separate",
        "phase_program",
        program.is_some()
    ])];
    let mut decisions = vec![];
    let mut bounded = vec![];
    let mut pipe = vec![json!([
        PIPE,
        "scope",
        ["expanded_130", "minimum_132"],
        [WARM, PAIRS, 64],
        "exclude_input_agent_stack_RSS_task",
        "setup_133_separate",
        KEY,
        program.is_some()
    ])];
    for (i, part) in PARTS.into_iter().enumerate() {
        let id = program::identity(i)?;
        let (digest, answer) = identity(i)?;
        let node = &raw[1][i];
        check(
            node.as_array().is_some_and(|v| v.len() == 5)
                && node[0] == digest
                && node[1] == json!([WARM, PAIRS, 64])
                && program.is_none_or(|p| p[1][i][0] == *id),
            "minimum_binding",
        )?;
        let setup = setup(&node[3], &answer)?;
        let minimum = 64 + 2 * id[3][1].as_u64().ok_or("minimum_size")?;
        pages.push(json!([
            KEY, part, "ranges_B", answer[2], answer[3], answer[4]
        ]));
        pages.push(json!([
            KEY,
            part,
            "same_program",
            id[4],
            id[5],
            id[7],
            id[8]
        ]));
        pages.push(json!([KEY, part, "setup_133_ns_min_p50_max_heap_B", setup]));
        pipe.push(json!([PIPE, part, "ranges_B", answer[2], answer[3], id[8]]));
        let baseline = compare(&mut pages, KEY, part, &node[2], minimum)?;
        let direct = compare(&mut pipe, PIPE, part, &node[4], minimum)?;
        check(
            baseline
                .0
                .iter()
                .zip(&direct.0)
                .all(|(a, b)| a[..4] == b[..4]),
            "minimum_shared",
        )?;
        decisions.push(baseline.1);
        bounded.push(direct.1);
    }
    pages.push(json!([
        KEY,
        "reuse_route",
        route(133, "original_ranges", &decisions)
    ]));
    pipe.push(json!([
        PIPE,
        "reuse_route",
        route(132, "original_ranges", &bounded)
    ]));
    pages.extend(pipe);
    Ok(pages)
}

pub(in crate::native) fn probe() -> Result<Value> {
    super::super::super::rules::prove()?;
    let raw = collect(&path("ZYME_HEAP")?)?;
    let pages = replay(&raw, &raw[2], None)?;
    Ok(
        json!({"pages":pages,"raw":raw,"authority":[],"dispatch":false,"retry":false,"promote":false}),
    )
}

#[test]
fn rejects_setup_swap_and_mismatched_work() -> Result<()> {
    let heap = json!("a".repeat(64));
    let pairs: Vec<Row> = (0..PAIRS as u64)
        .map(|j| [j, j % 2, 9000, 4096, 5000, 4096])
        .collect();
    let mut data = vec![];
    for i in 0..2 {
        let (digest, answer) = identity(i)?;
        data.push(json!([
            digest,
            [3, 31, 64],
            pairs,
            [sha(&answer)?, vec![[8000, 256]; PAIRS]],
            pairs
        ]));
    }
    let raw = json!([header(), data, heap]);
    let mut p = json!([
        program::header(),
        [[program::identity(0)?], [program::identity(1)?]]
    ]);
    let verify = |r: &Value| replay(r, &heap, Some(&p));
    let pages = verify(&raw)?;
    assert_eq!(pages[13][2]["selected"], 133);
    assert_eq!(pages[13][2]["speed_1000x"], false);
    assert_eq!(pages[23][2]["selected"], 132);
    assert!(
        pages
            .iter()
            .all(|row| serde_json::to_vec(row).unwrap().len() < 512)
    );
    for ptr in [
        "/0/4",
        "/2",
        "/1/0/0/0",
        "/1/0/0/1",
        "/1/1/0/2",
        "/1/0/0/3",
        "/1/0/4/2/2",
        "/1/1/1/2",
        "/1/0/2/0/0",
        "/1/1/2/0/1",
        "/1/1/2/1/5",
        "/1/0/3/0",
        "/1/1/3/1/0/1",
    ] {
        let mut bad = raw.clone();
        *bad.pointer_mut(ptr).unwrap() = json!(13);
        assert!(verify(&bad).is_err(), "{ptr}");
    }
    let mut bad = raw.clone();
    bad[1][0][3] = bad[1][1][3].clone();
    assert!(verify(&bad).is_err());
    bad = raw.clone();
    bad[1][1][2][0][4] = json!(9200);
    assert_eq!(verify(&bad)?[13][2]["decision"], "holdout");
    bad = raw.clone();
    for row in bad[1][1][2].as_array_mut().unwrap() {
        row[5] = json!(8000);
    }
    let split = verify(&bad)?;
    assert_eq!(split[13][2]["selected"], Value::Null);
    assert_eq!(split[23][2]["selected"], 132);
    p[1][1][0] = p[1][0][0].clone();
    assert!(replay(&raw, &heap, Some(&p)).is_err());
    Ok(())
}
