use super::*;

pub(crate) const FILE: &str = "wtn-zyme/source/src/native/duel/phase/events/snapshot/stage.rs";
pub(crate) const PROOF: (&str, &[u8]) = (
    "proof/ledger/event_stage.smt2",
    include_bytes!("../../../../../../../proof/ledger/event_stage.smt2"),
);
pub(crate) const LINKS: [(&str, &str); 2] = [
    ("wtn-zyme#snapshot_stage", FILE),
    ("wtn-zyme#event_stage_costs", FILE),
];
pub(crate) const PATHS: [&str; 6] = [
    PROOF.0,
    "src/book/fused/snapshot/stage.rs",
    "src/book/phase/source/stream.rs",
    "tests/capabilities/phase/stage.rs",
    "source/src/native/duel/phase/events/snapshot/stage.rs",
    "source/examples/zyme-heap/stage.rs",
];
const TOTAL: &str = "event_stage";
const COMPILER: &str = "stage_compile";
fn header() -> Value {
    json!([
        hash(PROOF.1),
        hash(include_bytes!("stage.rs")),
        hash(include_bytes!(
            "../../../../../../../src/book/fused/snapshot/stage.rs"
        )),
        hash(include_bytes!(
            "../../../../../../../src/book/phase/source/stream.rs"
        )),
        hash(include_bytes!("../../../../../../examples/zyme-meter.rs")),
        hash(include_bytes!("../../../../../../examples/zyme-heap.rs")),
        hash(include_bytes!(
            "../../../../../../examples/zyme-heap/stage.rs"
        )),
        hash(include_bytes!("../../../../../../../perf/src/meter.rs")),
        PAIRS,
        WARM
    ])
}

pub(super) struct Input {
    pub(super) wire: Vec<u8>,
    pub(super) reply: Vec<u8>,
    grant_at: usize,
}
impl Input {
    pub(super) fn new(
        mut q: Value,
        text: &[u8],
        receipt: &Value,
        read: &[u8],
        frame: &[u8],
    ) -> Result<Self> {
        q[6] = json!(text.len());
        let ticket = &receipt[3][2][2];
        let a = json!([120, ticket, read.len()]);
        let b = json!([142, receipt[2][1][3], frame.len(), ticket, hash(read)]);
        let mut wire = serde_json::to_vec(&q)?;
        wire.push(10);
        wire.extend_from_slice(text);
        let grant_at = wire.len();
        wire.extend(format!("{a}\n{b}\n").as_bytes());
        let reply = [format!("{receipt}\n").as_bytes(), read, frame].concat();
        Ok(Self {
            wire,
            reply,
            grant_at,
        })
    }

    fn costs(&self, heap: &Path) -> Result<Value> {
        let dir = launch::fresh(b"")?;
        let mut cmd = Command::new(heap);
        cmd.arg("144");
        let r = launch::capture(cmd, &dir.0, &self.wire, 8192)?;
        launch::image(&dir.0, b"")?;
        check(r.status.success() && r.stderr.is_empty(), "stage_heap")?;
        crate::record::record(&r.stdout)
    }

    fn paired(
        &self,
        e: &Episode,
        wt: &Path,
        zy: &Path,
        meter: &Path,
        mut candidate: Option<&mut session::Trial>,
    ) -> Result<(Vec<Sample>, Vec<[u64; 4]>)> {
        let mut costs = Vec::with_capacity(PAIRS);
        let mut n = 0;
        let pairs = e.paired(wt, || {
            let first = (n + WARM) % 2 == 1;
            if first && let Some(t) = candidate.as_deref_mut() {
                t.sample(e, meter, self, n)?;
            }
            let dir = launch::fresh(b"")?;
            let mut cmd = Command::new(meter);
            cmd.arg("144");
            let out = launch::isolated(cmd, &dir.0, &self.wire, self.reply.len())?;
            launch::image(&dir.0, b"")?;
            check(out.stdout == self.reply, "stage_bytes")?;
            let frame = &out.stdout[self.reply.len() - e.unit.frame.len()..];
            let run = e.run_bytes(zy, meter, frame)?;
            if n >= WARM {
                let i = (n - WARM) as u64;
                costs.push([i, i % 2, out.costs[0], out.costs[1]]);
            }
            if !first && let Some(t) = candidate.as_deref_mut() {
                t.sample(e, meter, self, n)?;
            }
            n += 1;
            Ok(run)
        })?;
        Ok((pairs, costs))
    }
}

fn link(id: &str, samples: &Value, data: &Value) -> Result<String> {
    Ok(hash(&serde_json::to_vec(&(id, samples, data))?))
}

pub(super) fn collect(
    wt: &Path,
    zy: &Path,
    meter: &Path,
    heap: &Path,
    mut trial: Option<&mut session::Trial>,
) -> Result<[Value; 2]> {
    let exe = hash(&std::fs::read(heap)?);
    let mut parts = Vec::new();
    let parent = super::gather(wt, zy, meter, |e, input| {
        let compiler = input.costs(heap)?;
        let (pairs, rows) = input.paired(e, wt, zy, meter, trial.as_deref_mut())?;
        if let Some(t) = trial.as_deref_mut() {
            t.finish()?;
        }
        let data = json!([rows, compiler]);
        let stamp = link(&e.id, &json!(pairs), &data)?;
        parts.push(json!([stamp, data]));
        Ok(pairs)
    })?;
    check(exe == hash(&std::fs::read(heap)?), "stage_binary")?;
    Ok([parent, json!([header(), exe, parts])])
}

pub(in crate::native::duel) fn joined(parent: &Value, stages: &Value) -> Result<Vec<Row>> {
    let mut rows = aggregate(parent)?;
    let cold: Vec<[u64; 4]> = serde_json::from_value(stages.clone())?;
    check(rows.len() == PAIRS && cold.len() == PAIRS, "stage_extent")?;
    for (r, [i, order, ns, peak]) in rows.iter_mut().zip(cold) {
        check(
            [i, order] == [r[0], r[1]] && ns > 0 && peak > 0 && r[4] > 0 && r[5] > 0,
            "stage_order",
        )?;
        r[4] = r[4].checked_add(ns).ok_or("stage_time")?;
        r[5] = r[5].max(peak);
    }
    Ok(rows)
}

pub(in crate::native::duel::phase::events) fn replay(
    parent: &Value,
    raw: &Value,
) -> Result<Vec<Value>> {
    check(
        raw.as_array().is_some_and(|a| a.len() == 3)
            && raw[0] == header()
            && crate::record::digest(&raw[1])
            && raw[2].as_array().is_some_and(|a| a.len() == PARTS.len()),
        "stage_header",
    )?;
    let mut pages = vec![
        json!([
            TOTAL,
            "scope",
            BASE,
            "release_144+142",
            "sum_elapsed_ns",
            "max_process_peak_B",
            "warm_files_cold_process",
            "supplied_grants",
            "no_fsync_ack",
            "equal_quote_120_142_ack_snapshot_file",
            PROOF.0,
            PAIRS,
            choice::LIMIT_BP
        ]),
        json!([
            COMPILER,
            "scope",
            "release_143+143+142",
            "release_144",
            "ns",
            "peak_live_heap_B",
            "prepared_inputs_same_output_buffer",
            "equal_quote_120_142",
            PAIRS,
            choice::LIMIT_BP
        ]),
    ];
    let mut stages = [Vec::new(), Vec::new()];
    for (i, name) in PARTS.into_iter().enumerate() {
        let (e, input) = fixture::case(i)?;
        let p = &parent[2][i];
        let entry = &raw[2][i];
        let data = &entry[1];
        let heat = &data[1];
        check(
            p[0] == e.id
                && entry.as_array().is_some_and(|v| v.len() == 2)
                && data.as_array().is_some_and(|v| v.len() == 2)
                && entry[0] == link(&e.id, &p[2], data)?
                && heat.as_array().is_some_and(|v| v.len() == 3)
                && heat[0] == hash(&input.wire)
                && heat[1] == hash(&input.reply),
            "stage_binding",
        )?;
        let compiler: Vec<Row> = serde_json::from_value(heat[2].clone())?;
        check(compiler.len() == PAIRS, "stage_heap_pairs")?;
        let total = joined(&p[2], &data[0])?;
        pages.push(json!([
            TOTAL,
            name,
            "shape",
            e.id,
            input.grant_at,
            input.wire.len(),
            input.reply.len(),
            heat[0],
            heat[1]
        ]));
        let pointers = paths(i);
        for (k, (key, rows)) in [(TOTAL, total), (COMPILER, compiler)]
            .into_iter()
            .enumerate()
        {
            let m = choice::assess(&rows).ok_or("stage_measure")?;
            for j in 0..2 {
                let metric = if k == 1 && j == 1 {
                    json!("heap_B")
                } else {
                    m["metrics"][j].clone()
                };
                pages.push(json!([
                    key,
                    name,
                    metric,
                    m["baseline"][j],
                    m["candidate"][j],
                    m["ratio_milli"][j]
                ]));
            }
            let stream = &pointers[k];
            pages.push(json!([
                key,
                name,
                "pairs",
                stream,
                m["eligible"],
                m["reasons"]
            ]));
            stages[k].push(m);
        }
    }
    for (key, base, metrics) in [
        (TOTAL, BASE, &stages[0]),
        (COMPILER, "143+143+142", &stages[1]),
    ] {
        pages.push(json!([
            key,
            "route",
            route(144, base, metrics),
            "host_grants_only"
        ]));
    }
    Ok(pages)
}

pub(in crate::native) fn probe() -> Result<Value> {
    super::super::super::super::rules::prove()?;
    let [parent, raw] = collect(
        &path("WTN")?,
        &path("ZYME_BRIDGE")?,
        &path("ZYME_METER")?,
        &path("ZYME_HEAP")?,
        None,
    )?;
    super::replay(&parent)?;
    Ok(
        json!({"pages":replay(&parent,&raw)?,"parent":parent,"raw":raw,"authority":[],"dispatch":false,"retry":false,"promote":false}),
    )
}

pub(in crate::native::duel) fn paths(i: usize) -> [Value; 2] {
    let p = format!("/ledger/raw/phase/3/11/2/{i}/1");
    [
        json!([format!("/ledger/raw/phase/3/10/2/{i}/2"), format!("{p}/0")]),
        json!(format!("{p}/1/2")),
    ]
}

#[test]
fn stage_replays_only_bound_pairs_and_holds_the_regressing_axis() -> Result<()> {
    let samples: Vec<Sample> = (0..PAIRS)
        .map(|i| (i, i % 2, [[400, 300], [300, 200], [80, 100]]))
        .collect();
    let time: Vec<_> = (0..PAIRS).map(|i| [i, i % 2, 50, 66]).collect();
    let heap: Vec<_> = (0..PAIRS).map(|i| [i, i % 2, 500, 900, 100, 200]).collect();
    let mut p = vec![];
    let mut raw = vec![];
    for i in 0..2 {
        let (e, input) = fixture::case(i)?;
        let data = json!([time, [hash(&input.wire), hash(&input.reply), heap]]);
        raw.push(json!([link(&e.id, &json!(samples), &data)?, data]));
        p.push(json!([e.id, 1, samples]));
    }
    let parent = json!([super::header(), fixture::build(2)?.id, p]);
    let mut raw = json!([header(), "ad".repeat(32), raw]);
    let pages = replay(&parent, &raw)?;
    assert!(
        pages
            .iter()
            .all(|v| serde_json::to_vec(v).unwrap().len() < 512)
    );
    for v in pages.iter().rev().take(2) {
        assert_eq!(v[2]["selected"], 144);
        assert_eq!(v[2]["authority"], json!([]));
        assert_eq!(v[2]["promote"], false);
    }
    assert_eq!(
        joined(&json!(samples), &json!(time))?[0],
        [0, 0, 700, 300, 130, 100]
    );
    for path in [
        "/0/1",
        "/1",
        "/2/0/0",
        "/2/0/1/0/0/2",
        "/2/1/1/1/0",
        "/2/1/1/1/1",
        "/2/1/1/1/2/0/4",
    ] {
        let mut bad = raw.clone();
        *bad.pointer_mut(path).unwrap() = json!(0);
        assert!(replay(&parent, &bad).is_err(), "{path}");
    }
    for (k, v) in [(0, 1), (1, 1), (2, 0), (2, u64::MAX), (3, 0)] {
        let mut bad = json!(time);
        bad[0][k] = json!(v);
        assert!(joined(&json!(samples), &bad).is_err());
    }
    assert!(joined(&json!(samples), &json!(&time[1..])).is_err());
    for row in raw[2][1][1][1][2].as_array_mut().unwrap() {
        row[5] = json!(1000);
    }
    raw[2][1][0] = json!(link(
        parent[2][1][0].as_str().unwrap(),
        &parent[2][1][2],
        &raw[2][1][1]
    )?);
    let pages = replay(&parent, &raw)?;
    let mut routes = pages.iter().rev();
    assert!(routes.next().unwrap()[2]["selected"].is_null());
    assert_eq!(routes.next().unwrap()[2]["selected"], 144);
    Ok(())
}
