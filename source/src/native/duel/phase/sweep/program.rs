use super::*;
use wtn_zyme::book::phase::batch::runs;

pub(crate) const KEY: &str = "phase_program";
pub(crate) const FILE: &str = "wtn-zyme/source/src/native/duel/phase/sweep/program.rs";
pub(crate) const PROOF: (&str, &[u8]) = (
    "proof/ledger/phase_program.smt2",
    include_bytes!("../../../../../../proof/ledger/phase_program.smt2"),
);
pub(crate) const PATHS: [&str; 7] = [
    PROOF.0,
    "src/book/phase/batch/runs.rs",
    "src/book/phase/batch/runs/tests.rs",
    "bridge/src/native/matched/phase/sweep/program.rs",
    "src/agent/context/calls/policy/tranche/phase/runs.rs",
    "tests/capabilities/phase/program.rs",
    "source/src/native/duel/phase/sweep/program.rs",
];

pub(super) fn header() -> Value {
    json!([
        hash(PROOF.1),
        hash(include_bytes!(
            "../../../../../../src/book/phase/batch/runs.rs"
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
        hash(include_bytes!("../../../../../../bridge/src/main.rs")),
        hash(include_bytes!("program.rs")),
        hash(&serde_json::to_vec(&batch::header()).unwrap())
    ])
}

pub(super) fn compile(
    data: &[u8],
    spec: &[[i32; 4]],
    legacy: &[u8],
) -> Result<(Value, Vec<u8>, u64)> {
    let q = json!([64, 130, hash(data), spec, 1048576]);
    let mut a = wtn_zyme::Agent::open(None).map_err(|_| "program_agent")?;
    let start = std::time::Instant::now();
    let answer = a.request(&q).map_err(|_| "program_compile")?;
    let ns = u64::try_from(start.elapsed().as_nanos())?;
    let bytes = hex::decode(answer[5].as_str().ok_or("program_bytes")?)?;
    let tag = runs::seal(&bytes);
    let mut expanded = vec![];
    let plan = runs::open(&bytes, &tag, &mut expanded).map_err(|_| "program_frame")?;
    let n = spec.iter().map(|r| r[3]).sum::<i32>();
    let words = batch::cost(spec);
    check(
        bytes.len() < legacy.len()
            && plan.cost() == words
            && answer
                == json!([
                    64,
                    130,
                    [n, plan.bounds(), words, 1048576],
                    bytes.len(),
                    hex::encode(tag),
                    hex::encode(&bytes),
                    false
                ])
            && expanded == legacy,
        "program_exact_expansion",
    )?;
    Ok((answer, bytes, ns))
}

pub(super) struct Candidate {
    id: Value,
    pub(super) frame: Vec<u8>,
    pub(super) tag: String,
    ns: u64,
}

impl Candidate {
    pub(super) fn new(input: &Input, i: usize) -> Result<Self> {
        let (compiled, frame, ns) = compile(&input.batch, batch::spec(i)?, &input.frame)?;
        let mut id = input.identity.clone();
        id[3][1] = json!(frame.len());
        id[5] = compiled[4].clone();
        id[8] = json!(hash(&serde_json::to_vec(&compiled)?));
        let tag = compiled[4].as_str().ok_or("program_seal")?.to_string();
        Ok(Self { id, frame, tag, ns })
    }
}

pub(super) fn identity(i: usize) -> Result<&'static Value> {
    static IDS: [std::sync::OnceLock<Value>; 2] = [const { std::sync::OnceLock::new() }; 2];
    let cell = IDS.get(i).ok_or("program_index")?;
    if let Some(id) = cell.get() {
        return Ok(id);
    }
    let id = Candidate::new(&Input::mixed(i)?, i)?.id;
    Ok(cell.get_or_init(|| id))
}

pub(in crate::native::duel) fn dual(wt: &Path, zy: &Path, meter: &Path) -> Result<[Value; 3]> {
    let mut imported = vec![];
    let (mut classic, mut packed) = (vec![], vec![]);
    for i in 0..2 {
        let job = Input::mixed(i)?;
        let candidate = Candidate::new(&job, i)?;
        let identity = ingest::bind(&job, &candidate.id)?;
        let [direct, other, stream] = pairs(&job, wt, zy, meter, "127", Some(&candidate))?;
        imported.push(json!([identity, 138, stream]));
        classic.push(json!([job.identity, job.compile_ns, direct]));
        packed.push(json!([candidate.id, candidate.ns, other]));
    }
    Ok([
        json!([batch::header(), classic]),
        json!([header(), packed]),
        json!([ingest::header(), imported]),
    ])
}

fn contrast(a: &Value, b: &Value) -> Result<Vec<Row>> {
    let legacy: Vec<Row> = serde_json::from_value(a.clone())?;
    let compact: Vec<Row> = serde_json::from_value(b.clone())?;
    check(
        legacy.len() == PAIRS && compact.len() == PAIRS,
        "program_pairs",
    )?;
    legacy
        .into_iter()
        .zip(compact)
        .map(|(old, new)| {
            check(old[..4] == new[..4], "program_shared_oracle")?;
            Ok([old[0], old[1], old[4], old[5], new[4], new[5]])
        })
        .collect()
}

pub(in crate::native::duel::phase) fn replay(
    legacy: &Value,
    raw: &Value,
    history: &Value,
) -> Result<Vec<Value>> {
    let mut out = verify_op(raw, history, 130)?;
    let mut last = out.pop().ok_or("program_route")?;
    let mut decisions = vec![];
    for (i, part) in PARTS.into_iter().enumerate() {
        let (a, b) = (&legacy[1][i], &raw[1][i]);
        check(a[0] == *batch::identity(i)?, "program_control")?;
        let wt: Vec<Row> = serde_json::from_value(b[2].clone())?;
        let mut joint = choice::assess(&wt).ok_or("program_wtn")?;
        let direct = contrast(&a[2], &b[2])?;
        let m = choice::assess(&direct).ok_or("program_delta")?;
        let no_loss = m["reasons"]
            .as_array()
            .ok_or("program_reasons")?
            .iter()
            .all(|r| r == "no_drop_gt_3pct");
        joint["eligible"] = json!(no_loss && joint["eligible"] == true);
        out.push(json!([
            KEY,
            part,
            "transport",
            [127, 130],
            [a[0][3][1], b[0][3][1]],
            "shared_WTN",
            no_loss,
            joint["eligible"],
            m["reasons"]
        ]));
        for j in 0..2 {
            out.push(json!([
                KEY,
                part,
                "127_vs_130",
                m["metrics"][j],
                m["baseline"][j],
                m["candidate"][j],
                m["ratio_milli"][j]
            ]));
        }
        decisions.push(joint);
    }
    last[2] = route(130, "wtn.snapshot", &decisions);
    last.as_array_mut()
        .ok_or("program_selection")?
        .push(json!("also_require_no_loss_vs_127"));
    out.push(last);
    Ok(out)
}

pub(in crate::native) fn probe() -> Result<Value> {
    super::super::super::rules::prove()?;
    let (wt, zy, meter) = (path("WTN")?, path("ZYME_BRIDGE")?, path("ZYME_METER")?);
    let history = lifecycle::verify(Some((&wt, &zy)))?;
    let [base, raw, source] = dual(&wt, &zy, &meter)?;
    let prior = verify(&base, &history, true)?;
    let pages = replay(&base, &raw, &history)?;
    Ok(
        json!({"ingest":source,"ingest_pages":ingest::replay(&source,&raw)?,"base":base,"prior":prior,"pages":pages,"raw":raw,"history":history,"authority":[],"dispatch":false,"retry":false,"promote":false}),
    )
}

#[test]
fn smaller_transport_cannot_hide_a_regression_or_borrow_an_unmatched_baseline() -> Result<()> {
    let history = lifecycle::verify(None)?;
    let entries = |n| {
        (0..PAIRS)
            .map(|j| [j, j % 2, 4_000_000, 3_000_000, n, 2000])
            .collect::<Vec<_>>()
    };
    let mut legacy = vec![];
    let mut packed = vec![];
    for i in 0..2 {
        legacy.push(json!([batch::identity(i)?, 7, entries(3000)]));
        packed.push(json!([identity(i)?, 9, entries(3000)]));
    }
    let base = json!([batch::header(), legacy]);
    let raw = json!([header(), packed]);
    let decision = |r: &Value| -> Result<Value> {
        Ok(replay(&base, r, &history)?.pop().ok_or("route")?[2].clone())
    };
    let good = decision(&raw)?;
    assert_eq!(good["selected"], 130);
    assert_eq!(good["speed_1000x"], true);
    assert_eq!(good["dispatch"], false);
    for k in [4, 5] {
        let mut regression = raw.clone();
        let value = if k == 4 { 3001 } else { 2001 };
        regression[1][1][2][0][k] = json!(value);
        let r = decision(&regression)?;
        assert_eq!(r["decision"], "holdout");
        assert!(r["selected"].is_null());
        assert_eq!(r["speed_1000x"], false);
    }
    for ptr in [
        "/0/1",
        "/1/1/0/3/1",
        "/1/0/0/5",
        "/1/1/2/9/2",
        "/1/0/2/13/3",
    ] {
        let mut bad = raw.clone();
        *bad.pointer_mut(ptr).unwrap() = json!(15);
        assert!(decision(&bad).is_err());
    }
    Ok(())
}
