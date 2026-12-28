use super::*;
use wtn_zyme::book::phase::batch::runs;

const KEY: &str = "phase_cursor";
pub(crate) const FILE: &str = "wtn-zyme/source/src/native/duel/phase/sweep/cursor.rs";
pub(crate) const PROOF: (&str, &[u8]) = (
    "proof/ledger/phase_cursor.smt2",
    include_bytes!("../../../../../../proof/ledger/phase_cursor.smt2"),
);
pub(crate) const PATHS: [&str; 4] = [
    PROOF.0,
    "src/book/phase/batch/runs/cursor.rs",
    "source/examples/zyme-heap/cursor.rs",
    "source/src/native/duel/phase/sweep/cursor.rs",
];

fn header() -> Value {
    json!([
        hash(PROOF.1),
        hash(include_bytes!("cursor.rs")),
        hash(include_bytes!(
            "../../../../../examples/zyme-heap/cursor.rs"
        )),
        hash(include_bytes!("../../../../../examples/zyme-heap.rs")),
        hash(include_bytes!("../../../../../../perf/src/meter.rs")),
        hash(&serde_json::to_vec(&program::header()).unwrap())
    ])
}

pub(in crate::native::duel) fn collect(heap: &Path) -> Result<Value> {
    let digest = hash(&std::fs::read(heap)?);
    let mut data = vec![];
    for i in 0..2 {
        let job = Input::mixed(i)?;
        let c = program::Candidate::new(&job, i)?;
        let mut input = u16::try_from(c.frame.len())?.to_le_bytes().to_vec();
        input.extend(&c.frame);
        input.extend(&job.batch);
        let root = launch::fresh(b"")?;
        let mut cmd = Command::new(heap);
        cmd.arg("130");
        let raw = launch::capture(cmd, &root.0, &input, 4096)?;
        check(
            raw.status.success() && raw.stderr.is_empty(),
            "cursor_meter",
        )?;
        launch::image(&root.0, b"")?;
        data.push(crate::record::record(&raw.stdout)?);
    }
    check(digest == hash(&std::fs::read(heap)?), "cursor_binary")?;
    Ok(json!([header(), digest, data]))
}

fn expected(i: usize) -> Result<Value> {
    let job = Input::mixed(i)?;
    let c = program::Candidate::new(&job, i)?;
    let mut buf = Vec::new();
    let tag = runs::seal(&c.frame);
    let a = runs::open(&c.frame, &tag, &mut buf).map_err(|_| "cursor_legacy")?;
    let b = runs::direct(&c.frame, &tag).map_err(|_| "cursor_program")?;
    check(
        a.cost() == b.cost()
            && a.bounds() == b.bounds()
            && a.revision() == b.revision()
            && a.limit() == b.limit()
            && hex::encode(tag) == c.tag,
        "cursor_equivalent",
    )?;
    drop(a);
    check(buf == job.frame, "cursor_original")?;
    let rows: usize = batch::spec(i)?.iter().map(|r| r[3] as usize).sum();
    let old = buf.capacity() + rows * 2 * size_of::<u32>();
    let output = 80 * rows;
    let working = output + rows * size_of::<[u16; 12]>();
    let indexed = output + rows * size_of::<[u16; 2]>();
    Ok(json!([
        c.tag,
        hash(&job.batch),
        hash(&job.answer),
        job.answer.len(),
        [old, old + working, old + indexed, output],
        [0, working, indexed, output]
    ]))
}

pub(in crate::native::duel::phase) fn replay(
    raw: &Value,
    heap: &Value,
    program: Option<&Value>,
) -> Result<Vec<Value>> {
    check(
        raw.as_array().is_some_and(|a| a.len() == 3)
            && raw[0] == header()
            && raw[1] == *heap
            && heap
                .as_str()
                .is_some_and(|s| s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit()))
            && raw[2].as_array().is_some_and(|a| a.len() == 2),
        "cursor_header",
    )?;
    let mut out = vec![];
    for (i, part) in PARTS.into_iter().enumerate() {
        let v = &raw[2][i];
        let id = program::identity(i)?;
        check(
            v == &expected(i)?
                && v[0] == id[5]
                && v[1] == id[4]
                && v[2] == id[7]
                && v[3] == id[3][2]
                && program.is_none_or(|p| p[1][i][0] == *id),
            "cursor_observed",
        )?;
        out.push(json!([
            KEY,
            part,
            "heap_B",
            ["expanded", "bounded"],
            [
                "open_peak",
                "snapshot_peak_including_plan",
                "indexed_peak_including_plan",
                "output_capacity"
            ],
            v[4],
            v[5]
        ]));
        out.push(json!([KEY, part, "same_program", id[5], id[7], id[3][2]]));
    }
    out.push(json!([
        KEY,
        "scope",
        "allocator_requested_live_B",
        "exclude_input_labels_index_stack_RSS",
        "phase_program",
        false
    ]));
    Ok(out)
}

pub(in crate::native) fn probe() -> Result<Value> {
    super::super::super::rules::prove()?;
    let raw = collect(&path("ZYME_HEAP")?)?;
    let pages = replay(&raw, &raw[1], None)?;
    Ok(
        json!({"pages":pages,"raw":raw,"authority":[],"dispatch":false,"retry":false,"promote":false}),
    )
}

#[test]
fn observed_peaks_require_the_same_program_output_and_allocator() -> Result<()> {
    let bin = json!("a".repeat(64));
    let raw = json!([header(), bin, [expected(0)?, expected(1)?]]);
    let program = json!([
        program::header(),
        [[program::identity(0)?], [program::identity(1)?]]
    ]);
    let verify = |r: &Value| replay(r, &bin, Some(&program));
    assert_eq!(verify(&raw)?.len(), 5);
    for ptr in [
        "/0/1", "/1", "/2/1/0", "/2/1/1", "/2/0/2", "/2/1/3", "/2/0/4/0", "/2/1/5/0", "/2/1/5/1",
        "/2/1/5/2", "/2/1/5/3",
    ] {
        let mut bad = raw.clone();
        *bad.pointer_mut(ptr).unwrap() = json!(1);
        assert!(verify(&bad).is_err());
    }
    let mut bad = program.clone();
    bad[1][1][0] = program[1][0][0].clone();
    assert!(replay(&raw, &bin, Some(&bad)).is_err());
    Ok(())
}
