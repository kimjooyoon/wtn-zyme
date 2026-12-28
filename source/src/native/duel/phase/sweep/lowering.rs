use super::*;

const KEY: &str = "phase_lowering";
pub(crate) const FILE: &str = "wtn-zyme/source/src/native/duel/phase/sweep/lowering.rs";
pub(crate) const PROOF: (&str, &[u8]) = (
    "proof/ledger/phase_lowering.smt2",
    include_bytes!("../../../../../../proof/ledger/phase_lowering.smt2"),
);
pub(crate) const PATHS: [&str; 7] = [
    PROOF.0,
    "src/book/phase/batch/runs/cursor/lower.rs",
    "src/book/phase/batch/runs/cursor/lower/tests.rs",
    "source/examples/zyme-heap/lowering.rs",
    "source/src/native/duel/phase/sweep/lowering.rs",
    "src/agent/context/calls/policy/tranche/phase/lowering.rs",
    "tests/capabilities/phase/lowering.rs",
];

fn header() -> Value {
    json!([
        hash(PROOF.1),
        hash(include_bytes!("lowering.rs")),
        hash(include_bytes!(
            "../../../../../examples/zyme-heap/lowering.rs"
        )),
        hash(include_bytes!("../../../../../examples/zyme-heap.rs")),
        hash(include_bytes!("../../../../../../perf/src/meter.rs")),
        hash(include_bytes!(
            "../../../../../../src/book/phase/batch/runs/cursor/lower.rs"
        )),
        hash(include_bytes!(
            "../../../../../../src/book/phase/batch/runs/directory.rs"
        )),
        hash(&serde_json::to_vec(&program::header()).unwrap())
    ])
}

fn request(i: usize, op: u8) -> Result<Vec<u8>> {
    Ok(serde_json::to_vec(&json!([
        64,
        op,
        program::identity(i)?[4],
        batch::spec(i)?,
        1048576
    ]))?)
}

fn identity(i: usize) -> Result<Value> {
    let answer = program::identity(i)?;
    let mut agent = wtn_zyme::Agent::open(None).map_err(|_| "lowering_agent")?;
    let mut q: Value = serde_json::from_slice(&request(i, 130)?)?;
    let old = agent.request(&q).map_err(|_| "lowering_old")?;
    q[1] = json!(132);
    let new = agent.request(&q).map_err(|_| "lowering_new")?;
    check(
        old == new && old[4] == answer[5] && hash(&serde_json::to_vec(&old)?) == answer[8],
        "lowering_changed",
    )?;
    Ok(json!([
        hash(&request(i, 130)?),
        hash(&request(i, 132)?),
        answer[8]
    ]))
}

pub(in crate::native::duel) fn collect(heap: &Path) -> Result<Value> {
    measure(heap, "132", header(), |i| request(i, 130))
}

pub(super) fn measure(
    heap: &Path,
    op: &str,
    header: Value,
    input: impl Fn(usize) -> Result<Vec<u8>>,
) -> Result<Value> {
    let digest = hash(&std::fs::read(heap)?);
    let mut data = vec![];
    for i in 0..2 {
        let dir = launch::fresh(b"")?;
        let mut cmd = Command::new(heap);
        cmd.arg(op);
        let raw = launch::capture(cmd, &dir.0, &input(i)?, 8192)?;
        check(
            raw.status.success() && raw.stderr.is_empty(),
            "lowering_meter",
        )?;
        launch::image(&dir.0, b"")?;
        data.push(crate::record::record(&raw.stdout)?);
    }
    check(hash(&std::fs::read(heap)?) == digest, "lowering_binary")?;
    Ok(json!([header, data, digest]))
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
        "lowering_header",
    )?;
    let mut pages = vec![json!([
        KEY,
        "scope",
        [130, 132],
        ["mean_ceil_request_ns", "requested_live_heap_B"],
        [WARM, PAIRS, 64],
        "exclude_input_agent_stack_RSS",
        "phase_program",
        program.is_some()
    ])];
    let mut decisions = vec![];
    for (i, part) in PARTS.into_iter().enumerate() {
        let id = program::identity(i)?;
        let node = &raw[1][i];
        check(
            node.as_array().is_some_and(|v| v.len() == 3)
                && node[0] == identity(i)?
                && node[1] == json!([WARM, PAIRS, 64])
                && program.is_none_or(|p| p[1][i][0] == *id),
            "lowering_binding",
        )?;
        let pairs: Vec<Row> = serde_json::from_value(node[2].clone())?;
        let minimum = 64 + 2 * id[3][1].as_u64().ok_or("lowering_size")?;
        check(
            pairs.len() == PAIRS
                && pairs.iter().all(|r| {
                    [3, 5]
                        .into_iter()
                        .all(|j| r[j] == pairs[0][j] && r[j] >= minimum)
                }),
            "lowering_samples",
        )?;
        let m = choice::assess(&pairs).ok_or("lowering_order")?;
        pages.push(json!([
            KEY,
            part,
            "same_program",
            id[4],
            id[5],
            id[7],
            id[8]
        ]));
        for (j, unit) in ["ns", "heap_B"].into_iter().enumerate() {
            pages.push(json!([
                KEY,
                part,
                unit,
                m["baseline"][j],
                m["candidate"][j],
                m["ratio_milli"][j]
            ]))
        }
        pages.push(json!([KEY, part, "eligible", m["eligible"], m["reasons"]]));
        decisions.push(m);
    }
    pages.push(json!([
        KEY,
        "route",
        route(132, "phase_program", &decisions)
    ]));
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
fn costs_cannot_cross_inputs_or_ascribe_a_host_gain() -> Result<()> {
    let bin = json!("a".repeat(64));
    let pairs: Vec<Row> = (0..PAIRS as u64)
        .map(|i| [i, i % 2, 4000, 4096, 2000, 2048])
        .collect();
    let raw = json!([
        header(),
        [
            [identity(0)?, [3, 31, 64], pairs],
            [identity(1)?, [3, 31, 64], pairs]
        ],
        bin
    ]);
    let mut p = json!([
        program::header(),
        [[program::identity(0)?], [program::identity(1)?]]
    ]);
    let verify = |r: &Value| replay(r, &bin, Some(&p));
    let pages = verify(&raw)?;
    assert_eq!(pages[9][2]["selected"], 132);
    assert_eq!(pages[9][2]["speed_1000x"], false);
    for ptr in [
        "/0/2",
        "/2",
        "/1/0/0/0",
        "/1/1/0/1",
        "/1/1/0/2",
        "/1/0/1/2",
        "/1/0/2/2/0",
        "/1/1/2/2/1",
        "/1/0/2/4/3",
        "/1/1/2/1/5",
    ] {
        let mut bad = raw.clone();
        *bad.pointer_mut(ptr).unwrap() = json!(9);
        assert!(verify(&bad).is_err(), "{ptr}");
    }
    let mut bad = raw.clone();
    bad[1][1][2].as_array_mut().unwrap().pop();
    assert!(verify(&bad).is_err());
    let mut slow = raw.clone();
    slow[1][1][2][30][4] = json!(5000);
    let held = verify(&slow)?;
    assert_eq!(held[9][2]["decision"], "holdout");
    assert_eq!(held[9][2]["selected"], Value::Null);
    p[1][0][0] = p[1][1][0].clone();
    assert!(replay(&raw, &bin, Some(&p)).is_err());
    Ok(())
}
