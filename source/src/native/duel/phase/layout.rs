use super::*;
use crate::native::duel::{columns::delta, path};
use wtn_zyme::{
    Agent,
    book::phase::{Plan, seal},
};

pub(crate) const FILE: &str = "wtn-zyme/source/src/native/duel/phase/layout.rs";
pub(crate) const PROOF: (&str, &[u8]) = (
    "proof/ledger/phase_layout.smt2",
    include_bytes!("../../../../../proof/ledger/phase_layout.smt2"),
);
const BASE: &[u8] = include_bytes!("../../../../examples/zyme-heap/phase/reference.rs");
const KEY: &str = "phase_layout";
const CASES: [(u8, usize); 19] = [
    (4, 3),
    (4, 11),
    (1, 0),
    (2, 0),
    (4, 0),
    (4, 1),
    (4, 4),
    (5, 8),
    (4, 9),
    (4, 10),
    (4, 5),
    (4, 6),
    (7, 5),
    (7, 6),
    (4, 7),
    (7, 1),
    (7, 2),
    (3, 8),
    (6, 7),
];

struct Corpus {
    tasks: Vec<Prepared>,
    input: Vec<u8>,
    reply: String,
    key: String,
    meta: Vec<Value>,
}
impl Corpus {
    fn new() -> Result<Self> {
        let mut agent = Agent::open(None).map_err(|_| "layout_agent")?;
        let mut input = vec![];
        let mut output = vec![];
        let mut tasks = vec![];
        let mut meta = vec![];
        let mut trace = vec![];
        for (mask, case) in CASES {
            let p = Prepared::new(mask, case)?;
            let plan = Plan::open(&p.frame, &seal(&p.frame)).map_err(|_| "layout_open")?;
            let pin = hash(&p.task.batch);
            let layout = agent
                .request(&json!([64, 115, pin, mask, p.spans]))
                .map_err(|_| "layout_compile")?;
            check(
                layout == json!([64, 115, p.tag, mask, plan.shape(), plan.layout(), false]),
                "layout_scope",
            )?;
            let [positions, visits] = plan.shape();
            let [mode, limit, dense] = plan.layout();
            let packed = p.task.answers.windows(7).any(|w| w == b"\"ends\":");
            check(
                (mode != 2 || packed)
                    && (mode >= 2 || !packed)
                    && limit <= visits
                    && dense <= positions,
                "layout_select",
            )?;
            let row = json!([
                case,
                mask,
                positions,
                visits,
                mode,
                limit,
                dense,
                packed,
                p.task.answers.len()
            ]);
            trace.push(json!([p.id, layout, row]));
            meta.push(row);
            output.extend_from_slice(&p.task.answers);
            serde_json::to_writer(&mut input, &(p.last, hex::encode(&p.frame)))?;
            input.push(10);
            tasks.push(p);
        }
        Ok(Self {
            tasks,
            input,
            reply: hash(&output),
            key: hash(&serde_json::to_vec(&trace)?),
            meta,
        })
    }

    fn header(&self) -> Value {
        json!([
            hash(PROOF.1),
            hash(delta::PROOF.1),
            hash(BASE),
            hash(&self.input),
            self.reply,
            self.key
        ])
    }
}

pub(in crate::native::duel) fn collect(
    wt: &Path,
    zy: &Path,
    meter: &Path,
    heap: &Path,
) -> Result<Value> {
    let c = Corpus::new()?;
    let mut samples = vec![];
    for (index, p) in c.tasks.iter().enumerate() {
        if index < 2 {
            samples.push(pairs(p, wt, zy, meter)?);
        } else {
            p.task
                .run(wt, 1)
                .map_err(|e| format!("{e}/layout_wtn_{index}"))?;
            p.run(zy, meter)
                .map_err(|e| format!("{e}/layout_zyme_{index}"))?;
        }
    }
    let bin = hash(&std::fs::read(heap)?);
    let root = launch::fresh(b"")?;
    let mut cmd = Command::new(heap);
    cmd.arg("115");
    let out = launch::capture(cmd, &root.0, &c.input, 32768)?;
    check(out.status.success() && out.stderr.is_empty(), "layout_exit")?;
    launch::image(&root.0, b"")?;
    let m = crate::record::record(&out.stdout)?;
    check(
        m.as_array().is_some_and(|a| a.len() == 3)
            && m[0] == hash(&c.input)
            && m[1] == c.reply
            && bin == hash(&std::fs::read(heap)?),
        "layout_measured",
    )?;
    Ok(json!([c.header(), bin, m[2], samples]))
}

pub(super) fn replay(v: &Value) -> Result<Vec<Value>> {
    let [head, bin, heap, samples] = v.as_array().ok_or("layout_result")?.as_slice() else {
        return Err("layout_shape".into());
    };
    let c = Corpus::new()?;
    check(
        *head == c.header() && crate::record::digest(bin),
        "layout_proof",
    )?;
    let rows = heap
        .as_array()
        .filter(|a| a.len() == CASES.len())
        .ok_or("layout_cases")?;
    let mut out = vec![
        Value::Null,
        json!([
            KEY,
            "bound",
            "2e15fdad1d6a315b4bc315e02f967a5ebbd57ef6",
            head[2],
            head[5],
            bin
        ]),
        json!([
            KEY,
            "fields",
            [
                "case",
                "mask",
                "positions",
                "visits",
                "mode",
                "run_cap",
                "initial_dense",
                "compact",
                "reply_B"
            ],
            ["peak_requested_B", "retained_B"],
            ["prior_zyme", "current_zyme"],
            "render_only",
            "exclude_ledger_and_process",
            "/ledger/raw/phase/4/2"
        ]),
        json!([
            KEY,
            "pairs",
            ["wtn.snapshot", 112],
            "warm_files_cold_process",
            "prepared_frame",
            "compile_separate",
            ["elapsed_ns", "peak_bytes"],
            ["min", "p50", "p95", "p99", "max", "spread_bp"],
            "worst_ratio_milli",
            PAIRS,
            choice::LIMIT_BP,
            "/ledger/raw/phase/4/3"
        ]),
    ];
    let mut wins = [0usize; 3];
    for (i, costs) in rows.iter().enumerate() {
        let [a, b]: [[usize; 2]; 2] = serde_json::from_value(costs.clone())?;
        let reply = c.tasks[i].task.answers.len();
        for [peak, held] in [a, b] {
            check(
                reply <= held && held <= peak && peak <= 1 << 22,
                "layout_bounds",
            )?;
        }
        check(b[1] == reply, "layout_retained_regression")?;
        wins[if a[0] > b[0] {
            0
        } else if a[0] == b[0] {
            1
        } else {
            2
        }] += 1;
        out.push(json!([KEY, "heap", i, c.meta[i], a, b]));
    }
    check(wins[2] == 0 && wins[0] > 0, "layout_heap_regression")?;
    out.push(json!([
        KEY,
        "heap_outcome",
        wins,
        ["lower", "equal", "higher"],
        "WTN_bytes_equal",
        "no_RSS_credit",
        head[0],
        head[4]
    ]));
    let pair = samples
        .as_array()
        .filter(|a| a.len() == 2)
        .ok_or("layout_arms")?;
    let mut stages = vec![];
    for (i, name) in ["train", "holdout"].into_iter().enumerate() {
        let points: Vec<Row> = serde_json::from_value(pair[i].clone())?;
        check(points.len() == PAIRS, "layout_pairs")?;
        let m = choice::assess(&points).ok_or("layout_pair")?;
        let p = &c.tasks[i];
        out.push(json!([
            KEY,
            name,
            i,
            ["stdin_B", p.task.reads.len(), p.frame.len()],
            "output_B",
            p.task.answers.len(),
            m["eligible"],
            m["reasons"]
        ]));
        for j in 0..2 {
            out.push(json!([
                KEY,
                name,
                m["metrics"][j],
                m["baseline"][j],
                m["candidate"][j],
                m["ratio_milli"][j]
            ]));
        }
        stages.push(m);
    }
    out[0] = json!([KEY, "route", route(112, "wtn.snapshot", &stages)]);
    Ok(out)
}

pub(in crate::native) fn probe() -> Result<Value> {
    super::super::rules::prove()?;
    let raw = collect(
        &path("WTN")?,
        &path("ZYME_BRIDGE")?,
        &path("ZYME_METER")?,
        &path("ZYME_HEAP")?,
    )?;
    Ok(
        json!({"pages":replay(&raw)?,"raw":raw,"authority":[],"promote":false,"dispatch":false,"retry":false}),
    )
}

#[cfg(test)]
mod tests;
