use super::*;
use crate::native::duel::path;
use std::time::Instant;
use wtn_zyme::{
    Agent,
    book::phase::{Plan, seal},
};

pub(crate) const FILE: &str = "wtn-zyme/source/src/native/duel/phase/pack.rs";
pub(crate) const PROOF: (&str, &[u8]) = (
    "proof/ledger/phase_pack.smt2",
    include_bytes!("../../../../../proof/ledger/phase_pack.smt2"),
);
const KEY: &str = "phase_pack";

pub(super) fn selector(part: usize) -> Result<Value> {
    let (first, step, n, w) = match part {
        0 => (0, 1, 8, 1),
        1 => (1023, -1, 2, 32),
        _ => return Err("pack_part".into()),
    };
    let parts: Vec<_> = (0..512)
        .map(|i| [first + i * n * step, step, n, w])
        .collect();
    Ok(json!([123, parts]))
}

pub(super) fn infer(index: usize) -> Result<(Prepared, Value, u64, Value)> {
    let (mask, trial) = match index {
        0 | 1 => (1, index),
        2 => (7, 3),
        3 => (7, 8),
        _ => return Err("pack_index".into()),
    };
    let mut p = Prepared::new(mask, trial)?;
    let row = std::str::from_utf8(&p.task.reads)?
        .lines()
        .next()
        .ok_or("pack_line")?;
    let mut args = row.split_ascii_whitespace();
    check(args.next() == Some(QUERIES[0]), "pack_query")?;
    let ids = args
        .map(|s| {
            s.strip_prefix('c')
                .ok_or("pack_id")?
                .parse::<u16>()
                .map_err(Into::into)
        })
        .collect::<Result<Vec<_>>>()?;
    let n = ids.len();
    let selector = json!([123, ids]);
    let req = json!([
        64,
        112,
        hash(&p.task.batch),
        mask,
        selector,
        2 * wtn_zyme::book::phase::MAX_FRAME
    ]);
    let mut agent = Agent::open(None).map_err(|_| "pack_agent")?;
    let start = Instant::now();
    let ans = agent.request(&req).map_err(|_| "pack_compile")?;
    let elapsed = start.elapsed().as_nanos().try_into()?;
    let frame = hex::decode(ans[5].as_str().ok_or("pack_hex")?)?;
    let tag = seal(&frame);
    let plan = Plan::open(&frame, &tag).map_err(|_| "pack_open")?;
    let ids_out = plan
        .segments()
        .flat_map(|(id, w)| std::iter::repeat_n(id, w));
    check(ids_out.eq(ids.iter().copied()), "pack_order")?;
    let mut visits = 0;
    let output = plan
        .render(0, |i| {
            visits += 1;
            if i >= p.last {
                None
            } else if i % 3 == 0 {
                Some("cancelled")
            } else {
                Some("offered")
            }
        })
        .map_err(|_| "pack_render")?;
    check(
        plan.shape() == [n, visits]
            && output == p.task.answers
            && visits <= n
            && hex::encode(plan.revision()) == req[2]
            && ans
                == json!([
                    64,
                    112,
                    [mask, n, visits, plan.bounds()],
                    frame.len(),
                    hex::encode(tag),
                    ans[5],
                    false
                ]),
        "pack_equivalence",
    )?;
    if index < 2 {
        let mut compact = req.clone();
        compact[4] = self::selector(index)?;
        check(
            frame == p.frame && agent.request(&compact).map_err(|_| "pack_fragments")? == ans,
            "pack_shared_frame",
        )?;
    } else {
        check(frame.len() <= p.frame.len() && visits == 1, "pack_collapse")?;
    }
    let logical = hash(&serde_json::to_vec(&req)?);
    let meta = json!([
        index,
        hash(&serde_json::to_vec(&p.id)?),
        logical,
        hash(&frame),
        hex::encode(tag),
        [
            mask,
            n,
            visits,
            p.task.reads.len(),
            p.frame.len(),
            frame.len(),
            output.len()
        ],
        hash(&output)
    ]);
    p.frame = frame;
    p.tag = hex::encode(tag);
    Ok((p, meta, elapsed, req))
}

pub(super) fn collect(
    wt: &Path,
    zy: &Path,
    meter: &Path,
    indexed: bool,
    mut sources: Option<&mut Vec<Value>>,
) -> Result<(Vec<Value>, Value, Value)> {
    let mut records = Vec::new();
    let mut series = Vec::new();
    let mut extra = Vec::new();
    for i in 0..4 {
        let (p, meta, ns, _) = infer(i)?;
        let trace = if i < 2 {
            p.task.run(wt, 0)?;
            p.task.run(zy, 72)?;
            let mut third = Vec::new();
            let points = measure(
                &p,
                wt,
                zy,
                meter,
                indexed.then_some(&mut third),
                sources.as_deref_mut(),
            )?;
            let record = json!([meta[1], p.ns, points]);
            let key = hash(&serde_json::to_vec(&record)?);
            if indexed {
                extra.push(json!([reduce::identity(&p)?, key, third]));
            }
            series.push(record);
            Some(key)
        } else {
            p.task.run(wt, 1)?;
            p.run(zy, meter)?;
            if indexed {
                p.indexed(zy, meter)?;
            }
            None
        };
        records.push(json!([meta, ns, trace]));
    }
    Ok((
        series,
        json!([hash(PROOF.1), records]),
        json!([reduce::header(), extra]),
    ))
}

pub(super) fn replay(raw: &Value, series: &[Value]) -> Result<Vec<Value>> {
    let [proof, entries] = raw.as_array().ok_or("pack_raw")?.as_slice() else {
        return Err("pack_schema".into());
    };
    let entries = entries.as_array().ok_or("pack_rows")?;
    check(
        entries.len() == 4 && series.len() == 2 && *proof == hash(PROOF.1),
        "pack_proof",
    )?;
    let mut rows = vec![
        json!([
            KEY,
            "scope",
            ["WTN.snapshot", 112],
            "ordered_ids",
            "prepared_frame",
            "compile_separate",
            "shared_phase_counts",
            PROOF.0,
            proof
        ]),
        json!([
            KEY,
            "fields",
            [
                "mask",
                "positions",
                "lookup_calls",
                "stdin_B",
                "explicit_frame_B",
                "packed_frame_B",
                "output_B"
            ],
            "compile_ns",
            "request",
            "frame",
            "reply"
        ]),
    ];
    let mut decisions = Vec::new();
    for (i, entry) in entries.iter().enumerate() {
        let [record, ns, trace] = entry.as_array().ok_or("pack_record")?.as_slice() else {
            return Err("pack_fields".into());
        };
        let (_, expected, _, _) = infer(i)?;
        check(
            *record == expected && ns.as_u64().is_some_and(|v| v > 0),
            "pack_identity",
        )?;
        let part = ["train", "holdout", "repeat", "fragmented"][i];
        rows.push(json!([
            KEY, part, record[5], ns, record[2], record[3], record[6]
        ]));
        let Some(p) = series.get(i) else {
            check(trace.is_null(), "pack_control")?;
            continue;
        };
        check(
            p.as_array().is_some_and(|v| v.len() == 3)
                && p[0] == record[1]
                && p[1].as_u64().is_some_and(|n| n > 0)
                && *trace == hash(&serde_json::to_vec(p)?),
            "pack_trace",
        )?;
        let points: Vec<Row> = serde_json::from_value(p[2].clone())?;
        check(points.len() == PAIRS, "pack_pairs")?;
        let m = choice::assess(&points).ok_or("pack_samples")?;
        rows.push(json!([
            KEY,
            part,
            "pairs",
            PAIRS,
            choice::LIMIT_BP,
            format!("/ledger/raw/phase/1/{i}/2"),
            m["reasons"]
        ]));
        for k in 0..2 {
            rows.push(json!([
                KEY,
                part,
                m["metrics"][k],
                m["baseline"][k],
                m["candidate"][k],
                m["ratio_milli"][k]
            ]));
        }
        decisions.push(m);
    }
    rows.push(json!([
        KEY,
        "route",
        route(112, "wtn.snapshot", &decisions)
    ]));
    Ok(rows)
}

pub(in crate::native) fn probe() -> Result<Value> {
    super::super::rules::prove()?;
    let (series, raw, _) = collect(
        &path("WTN")?,
        &path("ZYME_BRIDGE")?,
        &path("ZYME_METER")?,
        false,
        None,
    )?;
    Ok(
        json!({"pages":replay(&raw,&series)?,"raw":raw,"series":series,"authority":[],"promote":false,"dispatch":false,"retry":false}),
    )
}

#[test]
fn ordered_source_and_exact_shared_samples_are_required() -> Result<()> {
    let mut raw = json!([hash(PROOF.1), []]);
    let mut series = vec![];
    for i in 0..4 {
        let (_, meta, _, _) = infer(i)?;
        let seal = if i < 2 {
            let samples: Vec<_> = (0..PAIRS)
                .map(|j| [j, j % 2, 1000, 500, 200, 100])
                .collect();
            let arm = json!([meta[1], 1, samples]);
            let id = hash(&serde_json::to_vec(&arm)?);
            series.push(arm);
            Some(id)
        } else {
            None
        };
        raw[1].as_array_mut().unwrap().push(json!([meta, 1, seal]));
    }
    let out = replay(&raw, &series)?;
    assert_eq!(out.last().unwrap()[2]["selected"], 112);
    for key in [
        "/0",
        "/1/0/0/1",
        "/1/0/0/2",
        "/1/1/0/5/2",
        "/1/1/2",
        "/1/2/1",
        "/1/3/0/3",
    ] {
        let mut bad = raw.clone();
        *bad.pointer_mut(key).unwrap() = Value::Null;
        assert!(replay(&bad, &series).is_err(), "{key}");
    }
    series[1][2][0][3] = json!(20);
    assert!(replay(&raw, &series).is_err());
    Ok(())
}
