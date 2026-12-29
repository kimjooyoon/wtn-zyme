use super::*;
use std::path::PathBuf;

pub(crate) const FILE: &str = "wtn-zyme/source/src/native/duel/phase/events/snapshot/session.rs";
pub(crate) const PROOF: (&str, &[u8]) = (
    "proof/ledger/event_session.smt2",
    include_bytes!("../../../../../../../proof/ledger/event_session.smt2"),
);
pub(crate) const LINKS: [(&str, &str); 2] = [
    ("wtn-zyme#wtn_snapshot_session", FILE),
    ("wtn-zyme#event_session_costs", FILE),
];
pub(crate) const PATHS: [&str; 6] = [
    PROOF.0,
    "bridge/src/bin/wtn-zyme-stage.rs",
    "bridge/src/native/matched/phase/events/session.rs",
    "bridge/src/native/matched/phase/events/tests/session.rs",
    "source/src/native/duel/phase/events/snapshot/session.rs",
    "source/src/query/api/native/snapshots.rs",
];
const WTN: &str = "event_session";
const SPLIT: &str = "session_split";
const SCOPE: &str = "144+142";
fn header() -> Value {
    json!([
        hash(PROOF.1),
        hash(include_bytes!("session.rs")),
        hash(include_bytes!(
            "../../../../../../../bridge/src/bin/wtn-zyme-stage.rs"
        )),
        hash(include_bytes!("../../../../../../../bridge/src/main.rs")),
        hash(include_bytes!(
            "../../../../../../../bridge/src/native/matched/phase/events/session.rs"
        )),
        hash(include_bytes!(
            "../../../../../../../bridge/src/native/guard.rs"
        )),
        PAIRS,
        WARM
    ])
}

pub(super) struct Trial {
    program: PathBuf,
    parts: Vec<Vec<[u64; 4]>>,
    samples: Vec<[u64; 4]>,
}

impl Trial {
    fn launch(&self, e: &Episode, meter: &Path, input: &stage::Input) -> Result<[u64; 2]> {
        let d = launch::fresh(&e.seed)?;
        let mut cmd = Command::new(meter);
        cmd.arg(&self.program)
            .arg("145")
            .arg(&d.0)
            .args(&e.unit.words)
            .arg(e.unit.ticket[2].as_str().ok_or("session_key")?);
        let len = input.reply.len() + e.task.ack.len() + e.task.answers.len();
        let run = launch::isolated(cmd, &d.0, &input.wire, len)?;
        launch::image(&d.0, &e.task.batch)?;
        let expected = run
            .stdout
            .strip_prefix(input.reply.as_slice())
            .and_then(|v| v.strip_prefix(e.task.ack.as_slice()));
        check(expected == Some(e.task.answers.as_slice()), "session_reply")?;
        Ok(run.costs)
    }

    pub(super) fn sample(
        &mut self,
        e: &Episode,
        meter: &Path,
        input: &stage::Input,
        n: usize,
    ) -> Result<()> {
        let [ns, peak] = self.launch(e, meter, input)?;
        if n >= WARM {
            let i = (n - WARM) as u64;
            check(i == self.samples.len() as u64, "session_index")?;
            self.samples.push([i, i % 2, ns, peak]);
        }
        Ok(())
    }
    pub(super) fn finish(&mut self) -> Result<()> {
        check(self.samples.len() == PAIRS, "session_count")?;
        self.parts.push(std::mem::take(&mut self.samples));
        Ok(())
    }
}

fn pack(parent: &Value, stages: &Value, exe: &str, samples: &Value) -> Result<Value> {
    let head = header();
    let key = hash(&serde_json::to_vec(&(&head, exe, parent, stages, samples))?);
    Ok(json!([head, exe, samples, key]))
}

pub(in crate::native::duel::phase::events) fn collect(
    wt: &Path,
    zy: &Path,
    meter: &Path,
    heap: &Path,
) -> Result<[Value; 3]> {
    let mut trial = Trial {
        program: path("ZYME_STAGE")?,
        parts: Vec::new(),
        samples: Vec::new(),
    };
    let before = hash(&std::fs::read(&trial.program)?);
    let (dense, input) = fixture::case(2)?;
    trial.launch(&dense, meter, &input)?;
    let [parent, stages] = stage::collect(wt, zy, meter, heap, Some(&mut trial))?;
    check(
        before == hash(&std::fs::read(&trial.program)?),
        "session_binary",
    )?;
    let raw = pack(&parent, &stages, &before, &json!(trial.parts))?;
    Ok([parent, stages, raw])
}

pub(in crate::native::duel) struct Series {
    pub(in crate::native::duel) key: &'static str,
    pub(in crate::native::duel) path: Value,
    pub(in crate::native::duel) rows: Vec<Row>,
    pub(in crate::native::duel) scope: &'static str,
}

pub(in crate::native::duel) fn series(
    parent: &Value,
    stages: &Value,
    raw: &Value,
    i: usize,
) -> Result<[Series; 2]> {
    let both = stage::joined(&parent[2][i][2], &stages[2][i][1][0])?;
    let data: Vec<[u64; 4]> = serde_json::from_value(raw[2][i].clone())?;
    check(data.len() == PAIRS, "session_extent")?;
    let original = format!("/ledger/raw/phase/3/10/2/{i}/2");
    let single = format!("/ledger/raw/phase/3/12/2/{i}");
    let mut one = Series {
        key: WTN,
        path: json!([original, single]),
        rows: Vec::with_capacity(PAIRS),
        scope: "add_snapshot_vs_145_sum_ns_max_peak",
    };
    let mut two = Series {
        key: SPLIT,
        path: json!([
            original,
            format!("/ledger/raw/phase/3/11/2/{i}/1/0"),
            single
        ]),
        rows: Vec::with_capacity(PAIRS),
        scope: "144_142_vs_145_sum_ns_max_peak",
    };
    for (k, ([id, order, a, b, c, d], [j, who, ns, peak])) in both.into_iter().zip(data).enumerate()
    {
        check(
            [id, order] == [j, who] && j == k as u64 && who == j % 2 && ns != 0 && peak != 0,
            "session_order",
        )?;
        one.rows.push([id, order, a, b, ns, peak]);
        two.rows.push([id, order, c, d, ns, peak]);
    }
    Ok([one, two])
}

pub(in crate::native::duel::phase::events) fn replay(
    parent: &Value,
    stages: &Value,
    raw: &Value,
) -> Result<Vec<Value>> {
    let exe = raw[1].as_str().ok_or("session_hash")?;
    check(
        crate::record::digest(&raw[1])
            && raw[2].as_array().is_some_and(|v| v.len() == PARTS.len())
            && pack(parent, stages, exe, &raw[2])? == *raw,
        "session_binding",
    )?;
    let mut pages = vec![];
    for (key, baseline) in [(WTN, BASE), (SPLIT, SCOPE)] {
        pages.push(json!([
            key,
            "scope",
            baseline,
            145,
            "sum_elapsed_ns",
            "max_process_peak_B",
            "warm_files_cold_process",
            "supplied_grants",
            "no_fsync_ack",
            "equal_quote_120_142_ack_snapshot_file",
            PROOF.0,
            PAIRS,
            choice::LIMIT_BP,
            exe
        ]));
    }
    let mut stages_ok = vec![];
    for (i, part) in PARTS.into_iter().enumerate() {
        let mut ok = json!({"eligible":true,"speed_1000x":true,"memory_1000x":true});
        for s in series(parent, stages, raw, i)? {
            let m = choice::assess(&s.rows).ok_or("session_cost")?;
            for j in 0..2 {
                pages.push(json!([
                    s.key,
                    part,
                    m["metrics"][j],
                    m["baseline"][j],
                    m["candidate"][j],
                    m["ratio_milli"][j]
                ]));
            }
            pages.push(json!([
                s.key,
                part,
                "pairs",
                s.path,
                m["eligible"],
                m["reasons"]
            ]));
            for key in ["eligible", "speed_1000x", "memory_1000x"] {
                if m[key] != true {
                    ok[key] = json!(false);
                }
            }
        }
        stages_ok.push(ok);
    }
    let verdict = route(145, SCOPE, &stages_ok);
    for key in [WTN, SPLIT] {
        pages.push(json!([
            key,
            "route",
            verdict,
            "require_both",
            "host_grants_only"
        ]));
    }
    Ok(pages)
}

pub(in crate::native) fn probe() -> Result<Value> {
    super::super::super::super::rules::prove()?;
    let [parent, stages, raw] = collect(
        &path("WTN")?,
        &path("ZYME_BRIDGE")?,
        &path("ZYME_METER")?,
        &path("ZYME_HEAP")?,
    )?;
    super::replay(&parent)?;
    stage::replay(&parent, &stages)?;
    Ok(
        json!({"pages":replay(&parent,&stages,&raw)?,"parent":parent,"stages":stages,"raw":raw,
        "authority":[],"dispatch":false,"retry":false,"promote":false}),
    )
}

#[test]
fn session_preserves_both_baselines_and_never_averages_away_a_loss() -> Result<()> {
    let base: Vec<Sample> = (0..PAIRS)
        .map(|i| (i, i % 2, [[40, 30], [20, 40], [12, 31]]))
        .collect();
    let split: Vec<_> = (0..PAIRS).map(|i| [i, i % 2, 18, 20]).collect();
    let one: Vec<_> = (0..PAIRS).map(|i| [i, i % 2, 10, 10]).collect();
    let parent = json!([1, 2, [[1, 2, base], [3, 4, base]]]);
    let stages = json!([1, 2, [[1, [split]], [2, [split]]]]);
    let exe = "07".repeat(32);
    let input = json!([one, one]);
    let raw = pack(&parent, &stages, &exe, &input)?;
    let pages = replay(&parent, &stages, &raw)?;
    assert!(pages.iter().all(|r| r.to_string().len() < 512));
    let [a, b] = series(&parent, &stages, &raw, 1)?;
    assert_eq!(a.rows[30], [30, 0, 60, 40, 10, 10]);
    assert_eq!(b.rows[1], [1, 1, 30, 31, 10, 10]);
    for page in pages.iter().rev().take(2) {
        assert_eq!(page[2]["selected"], 145);
        assert_eq!(page[2]["dispatch"], false);
        assert_eq!(page[2]["promote"], false);
    }
    for pointer in ["/0/2", "/1", "/2/1/7/2", "/3"] {
        let mut bad = raw.clone();
        *bad.pointer_mut(pointer).unwrap() = json!(0);
        assert!(replay(&parent, &stages, &bad).is_err());
    }
    for (field, n) in [(0, 8), (1, 0), (2, 0), (3, 0)] {
        let mut bad = input.clone();
        bad[1][7][field] = json!(n);
        assert!(replay(&parent, &stages, &pack(&parent, &stages, &exe, &bad)?).is_err());
    }
    for (i, v) in [(0, 31), (1, 32)] {
        let mut worse = input.clone();
        for row in worse[1].as_array_mut().unwrap() {
            row[2 + i] = json!(v);
        }
        let hold = replay(&parent, &stages, &pack(&parent, &stages, &exe, &worse)?)?;
        for page in hold.iter().rev().take(2) {
            assert_eq!(page[2]["decision"], "holdout");
            assert!(page[2]["selected"].is_null());
        }
    }
    let mut changed = parent.clone();
    changed[2][1][2][2][2][0][1] = json!(35);
    assert!(replay(&changed, &stages, &raw).is_err());
    Ok(())
}
