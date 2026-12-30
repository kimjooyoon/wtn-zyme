use super::*;
use std::io::{self, Read};
use wtn_zyme::book::phase::batch::snapshot;

pub(in crate::native) mod decimal;

const KEY: &str = "phase_ingest";
pub(crate) const FILE: &str = "wtn-zyme/source/src/native/duel/phase/sweep/ingest.rs";
pub(crate) const PROOF: (&str, &[u8]) = (
    "proof/ledger/phase_ingest.smt2",
    include_bytes!("../../../../../../proof/ledger/phase_ingest.smt2"),
);
pub(crate) const PATHS: [&str; 9] = [
    PROOF.0,
    "src/book/phase/batch/snapshot.rs",
    "src/book/phase/batch/snapshot/scan.rs",
    "src/book/phase/batch/snapshot/tests.rs",
    "bridge/src/native/matched/phase/sweep/snapshot.rs",
    "source/src/native/duel/phase/sweep/ingest.rs",
    "src/agent/context/calls/policy/tranche/phase/ingest.rs",
    "src/agent/context/calls/capabilities/query/show/history/ingest.rs",
    "tests/capabilities/phase/ingest.rs",
];

pub(super) fn header() -> Value {
    json!([
        hash(PROOF.1),
        hash(include_bytes!("ingest.rs")),
        hash(include_bytes!(
            "../../../../../../src/book/phase/batch/snapshot.rs"
        )),
        hash(include_bytes!(
            "../../../../../../src/book/phase/batch/snapshot/scan.rs"
        )),
        hash(include_bytes!(
            "../../../../../../src/book/phase/batch/compact.rs"
        )),
        hash(include_bytes!("../sweep.rs")),
        hash(include_bytes!("../../../../../examples/zyme-meter.rs")),
        hash(&serde_json::to_vec(&program::header()).unwrap()),
        hash(decimal::PROOF.1),
        hash(include_bytes!("ingest/decimal.rs"))
    ])
}

pub(super) fn control(
    zy: &Path,
    dir: &Path,
    ledger: &[u8],
    src: &[u8],
    expected: &[u8],
) -> Result<()> {
    let mut cmd = Command::new(zy);
    cmd.arg("138")
        .arg(dir)
        .arg(hash(ledger))
        .arg(hash(src))
        .args(SCOPE);
    let o = launch::capture(cmd, dir, src, expected.len())?;
    check(
        o.status.success() && o.stderr.is_empty() && o.stdout == expected,
        "ingest_control",
    )
}

struct Parts<'a>(std::vec::IntoIter<&'a [u8]>);
impl Read for Parts<'_> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        while let Some(part) = self.0.as_mut_slice().first_mut() {
            if !part.is_empty() {
                return part.read(buf);
            }
            self.0.next();
        }
        Ok(0)
    }
}

fn identity(id: &Value) -> Result<Value> {
    let rows = id[0]
        .as_array()
        .ok_or("ingest_spec")?
        .iter()
        .try_fold(0u64, |n, r| n.checked_add(r[3].as_u64()?))
        .ok_or("ingest_rows")?;
    Ok(json!([
        [id[3][0], rows, id[2][2]],
        id[6],
        id[4],
        id[5],
        id[7],
        id[8],
        id[3][1],
        id[3][2]
    ]))
}

pub(super) fn bind(job: &Input, id: &Value) -> Result<Value> {
    let input = Parts(job.parts().into_iter());
    let mut rev = [0u8; 32];
    hex::decode_to_slice(id[4].as_str().ok_or("ingest_pin")?, &mut rev)?;
    let receipt = snapshot::compile(&rev, io::BufReader::new(input), 1048576)
        .map_err(|_| "ingest_source")?
        .receipt(16384);
    let expected = identity(id)?;
    check(
        receipt[2] == expected[0]
            && receipt[3] == expected[1]
            && receipt[4][4] == expected[3]
            && hash(&serde_json::to_vec(&receipt[4])?) == expected[5],
        "ingest_bind",
    )?;
    Ok(expected)
}

pub(super) fn timed(job: &Input, zy: &Path, meter: &Path, parts: &[&[u8]]) -> Result<[u64; 2]> {
    let root = launch::fresh(&job.batch)?;
    let mut cmd = Command::new(meter);
    cmd.arg(zy)
        .arg("138")
        .arg(&root.0)
        .arg(job.identity[4].as_str().ok_or("ingest_revision")?)
        .arg(job.identity[6].as_str().ok_or("ingest_approval")?)
        .args(SCOPE);
    let m = launch::measured_parts(cmd, &root.0, parts, job.answer.len())?;
    launch::image(&root.0, &job.batch)?;
    check(m.stdout == job.answer, "ingest_answer")?;
    Ok(m.costs)
}

pub(in crate::native::duel::phase) fn replay(raw: &Value, program: &Value) -> Result<Vec<Value>> {
    check(
        raw.as_array().is_some_and(|v| v.len() == 2)
            && (raw[0] == header() || raw[0] == decimal::archived())
            && raw[1].as_array().is_some_and(|v| v.len() == 2)
            && program[0] == program::header(),
        "ingest_header",
    )?;
    let mut pages = vec![
        json!([
            KEY,
            "scope",
            ["WTN.snapshot", 138],
            "identical_stdin",
            "sha256_parse_inverse_included",
            "cold_process_warm_file",
            WARM,
            PAIRS,
            choice::LIMIT_BP
        ]),
        json!([
            KEY,
            "proof",
            PROOF.0,
            raw[0][0],
            "/ledger/raw/phase/16/0",
            "shared_WTN",
            "phase_program"
        ]),
    ];
    let mut decisions = vec![];
    for (i, part) in PARTS.into_iter().enumerate() {
        let v = &raw[1][i];
        let id = program::identity(i)?;
        check(
            v.as_array().is_some_and(|a| a.len() == 3)
                && v[0] == identity(id)?
                && v[1] == 138
                && program[1][i][0] == *id,
            "ingest_identity",
        )?;
        let rows: Vec<Row> = serde_json::from_value(v[2].clone())?;
        let shared: Vec<Row> = serde_json::from_value(program[1][i][2].clone())?;
        check(
            rows.len() == PAIRS
                && shared.len() == PAIRS
                && rows.iter().zip(&shared).all(|(a, b)| a[..4] == b[..4]),
            "ingest_shared",
        )?;
        let m = choice::assess(&rows).ok_or("ingest_samples")?;
        let spec = &v[0];
        pages.push(json!([
            KEY,
            part,
            "source_B_rows_positions",
            spec[0],
            "prepared_B",
            spec[6],
            "reply_B",
            spec[7]
        ]));
        pages.push(json!([
            KEY,
            part,
            "source_revision_seal_reply_receipt",
            spec[1],
            spec[2],
            spec[3],
            spec[4],
            spec[5]
        ]));
        for j in 0..2 {
            pages.push(json!([
                KEY,
                part,
                m["metrics"][j],
                m["baseline"][j],
                m["candidate"][j],
                m["ratio_milli"][j]
            ]))
        }
        pages.push(json!([
            KEY,
            part,
            "pairs",
            format!("/ledger/raw/phase/16/1/{i}/2"),
            m["eligible"],
            m["reasons"]
        ]));
        decisions.push(m)
    }
    pages.push(json!([
        KEY,
        "route",
        route(138, "wtn.snapshot", &decisions),
        "independent_source_approval",
        "no_implicit_dispatch"
    ]));
    Ok(pages)
}

#[test]
fn identical_input_requires_shared_wtn_measurements_and_attested_program() -> Result<()> {
    let pairs: Vec<Row> = (0..PAIRS)
        .map(|j| [j as u64, (j % 2) as u64, 5000, 6000, 4, 5])
        .collect();
    let (mut first, mut shared) = (vec![], vec![]);
    for i in 0..2 {
        let id = program::identity(i)?;
        first.push(json!([identity(id)?, 138, pairs]));
        shared.push(json!([id, 44, pairs]));
    }
    let program = json!([program::header(), shared]);
    let raw = json!([header(), first]);
    let pages = replay(&raw, &program)?;
    assert_eq!(pages[12][2]["selected"], 138);
    for p in [
        "/0/0",
        "/1/0/0/0/0",
        "/1/0/0/3",
        "/1/1/0/1",
        "/1/1/0/5",
        "/1/1/1",
        "/1/0/2/3/2",
        "/1/1/2/30/3",
        "/1/1/2/2/1",
    ] {
        let mut bad = raw.clone();
        *bad.pointer_mut(p).unwrap() = json!(55);
        assert!(replay(&bad, &program).is_err(), "{p}");
    }
    let mut bad = raw.clone();
    bad[1][1][2][30][5] = json!(7000);
    let route = &replay(&bad, &program)?[12][2];
    assert_eq!(route["decision"], "holdout");
    assert!(route["selected"].is_null());
    assert_eq!(route["speed_1000x"], false);
    Ok(())
}
