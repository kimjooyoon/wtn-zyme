use super::super::{Proof, get, repeat};
use super::*;
use crate::native::duel::choice::{gain, spread};
use crate::plan::{MAX_SPREAD_BP, MIN_PAIRS};

const _: () = assert!(PAIRS == MIN_PAIRS);
const ARMS: [&str; 4] = ["wtn", "kernel", "batch", "projector"];

macro_rules! pinned {
    ($path:literal) => {
        ($path, include_bytes!(concat!("../../../../", $path)))
    };
}
const POLICY: &[(&str, &[u8])] = &[
    pinned!("bridge/sparse.toml"),
    pinned!("ci/ledger-pairs.sh"),
    pinned!("src/floor.rs"),
    pinned!("src/floor/generated.rs"),
    pinned!("proof/ledger/floor.smt2"),
    pinned!("tests/original/floor.rs"),
    pinned!("tests/original/floor_rule.rs"),
    ("source/src/advance/image.rs", include_bytes!("../image.rs")),
    pinned!("source/src/advance/report.rs"),
    pinned!("src/equivalence.rs"),
    pinned!("src/equivalence/folded.rs"),
    pinned!("src/equivalence/checkpoint.rs"),
    pinned!("src/equivalence/floor.rs"),
    pinned!("src/checkpoint/folded.rs"),
    pinned!("src/checkpoint.rs"),
    pinned!("src/checkpoint/generated.rs"),
    pinned!("proof/ledger/checkpoint.smt2"),
    (
        "tests/original/checkpoint.rs",
        include_bytes!("../../../../tests/original/checkpoint.rs"),
    ),
    pinned!("source/src/advance/award/checkpoint.rs"),
    ("source/src/advance.rs", include_bytes!("../../advance.rs")),
    (
        "src/award/index.rs",
        include_bytes!("../../../../src/award/index.rs"),
    ),
    (
        "proof/ledger/discovery_order.smt2",
        include_bytes!("../../../../proof/ledger/discovery_order.smt2"),
    ),
    (
        "source/src/advance/award/order.rs",
        include_bytes!("order.rs"),
    ),
    (
        "src/award/project.rs",
        include_bytes!("../../../../src/award/project.rs"),
    ),
    (
        "source/src/advance/award/discovery.rs",
        include_bytes!("discovery.rs"),
    ),
    (
        "tests/original/discovery.rs",
        include_bytes!("../../../../tests/original/discovery.rs"),
    ),
    (
        "tests/original/discovery_policy.rs",
        include_bytes!("../../../../tests/original/discovery_policy.rs"),
    ),
    (
        "proof/ledger/discovery.smt2",
        include_bytes!("../../../../proof/ledger/discovery.smt2"),
    ),
    ("src/award.rs", include_bytes!("../../../../src/award.rs")),
    ("src/lib.rs", include_bytes!("../../../../src/lib.rs")),
    ("src/kernel.rs", include_bytes!("../../../../src/kernel.rs")),
    (
        "src/kernel/arm.rs",
        include_bytes!("../../../../src/kernel/arm.rs"),
    ),
    ("ci/review.sh", include_bytes!("../../../../ci/review.sh")),
    (
        "bridge/examples/review-cost.rs",
        include_bytes!("../../../../bridge/examples/review-cost.rs"),
    ),
    (
        "source/src/advance/award/series.rs",
        include_bytes!("series.rs"),
    ),
    (
        "source/src/native/duel/original.rs",
        include_bytes!("../../native/duel/original.rs"),
    ),
    (
        "source/src/native/duel/columns/samples.rs",
        include_bytes!("../../native/duel/columns/samples.rs"),
    ),
    (
        "source/src/advance/award/choice.rs",
        include_bytes!("choice.rs"),
    ),
    ("source/src/advance/award.rs", include_bytes!("../award.rs")),
    (
        "source/src/advance/repeat.rs",
        include_bytes!("../repeat.rs"),
    ),
    (
        "source/src/advance/remote.rs",
        include_bytes!("../remote.rs"),
    ),
    ("source/src/plan.rs", include_bytes!("../../plan.rs")),
    (
        "source/src/native/duel/choice.rs",
        include_bytes!("../../native/duel/choice.rs"),
    ),
];

struct Case<const N: usize = 4> {
    series: [[u64; PAIRS]; N],
    first: [u64; N],
    prove: u64,
}

impl Case {
    fn parse(row: &Value) -> Result<Self> {
        let proj = &row["projector"];
        let [a, b, c]: [[u64; PAIRS]; 3] = serde_json::from_value(row["samples_ns"].clone())?;
        let series = [a, b, c, serde_json::from_value(proj["samples_ns"].clone())?];
        let [a, b, c]: [u64; 3] = serde_json::from_value(row["first_ns"].clone())?;
        let first = [a, b, c, proj["first_ns"].as_u64().ok_or("review_first")?];
        let prove = proj["prove_ns"].as_u64().ok_or("review_prove")?;
        require(
            !first.contains(&0) && prove > 0 && series.iter().all(|s| !s.contains(&0)),
            "review_clock",
        )?;
        Ok(Self {
            series,
            first,
            prove,
        })
    }
}

struct Record {
    origin: Value,
    build: Value,
    image: u64,
    cases: [Case; 4],
    order: Case<3>,
    floor: [Case<{ checkpoint::WIDTH }>; checkpoint::NAMES.len()],
}

fn collect(proof: &Proof, files: &Bytes) -> Result<Record> {
    let receipt = &proof.controls["award"];
    let raw = get(files, archive::AWARD)?;
    require(
        receipt["sha256"] == hash(raw)
            && receipt["projector"]["feature"] == "wtn-zyme#reward.review_batch",
        "review_receipt",
    )?;
    let v = crate::record::record(raw)?;
    let image = v["image_B"]
        .as_u64()
        .filter(|n| (1..=IMAGE_LIMIT).contains(n) && receipt["image_B"] == *n)
        .ok_or("review_image_bytes")?;
    require(
        proof.source == v["origin"] && receipt["build"] == stamp(&v["build"], false)?,
        "review_origin",
    )?;
    let cases = v["cases"]
        .as_array()
        .ok_or("review_cases")?
        .iter()
        .map(Case::parse)
        .collect::<Result<Vec<_>>>()?;
    let batch = &v["discovery"]["order"];
    require(
        receipt["discovery"]["order"] == validate_order(batch)?,
        "order_receipt",
    )?;
    let order = Case {
        series: serde_json::from_value(batch["samples_ns"].clone())?,
        first: serde_json::from_value(batch["first_ns"].clone())?,
        prove: 0,
    };
    let origin = json!([proof.source, proof.artifact, receipt["sha256"]]);
    let gates = &v["checkpoint"];
    require(
        receipt["checkpoint"] == verify_checkpoint(gates)?,
        "checkpoint_receipt",
    )?;
    let read = |i: usize| -> Result<Case<{ checkpoint::WIDTH }>> {
        let row = &gates["cases"][i];
        Ok(Case {
            series: serde_json::from_value(row["samples_ns"].clone())?,
            first: serde_json::from_value(row["first_ns"].clone())?,
            prove: 0,
        })
    };
    Ok(Record {
        origin,
        order,
        floor: [read(0)?, read(1)?, read(2)?],
        build: v["build"].clone(),
        image,
        cases: cases.try_into().map_err(|_| "review_cases")?,
    })
}

fn verdict(name: &str, pair: [&Case; 2], aligned: bool) -> Value {
    compare_arms(name, &ARMS, pair, aligned)
}

fn compare_arms<const N: usize>(
    name: &str,
    arms: &[&str; N],
    pair: [&Case<N>; 2],
    aligned: bool,
) -> Value {
    let mut holds = vec![];
    if !aligned {
        holds.push(json!(["build"]));
    }
    let mut best = u64::MAX;
    let mut worst = 0;
    let mut bounds = Vec::with_capacity(N);
    for (i, arm) in arms.iter().enumerate() {
        let [a, b] = pair.map(|r| &r.series[i]);
        if a == b {
            holds.push(json!(["duplicate_series", arm]));
        }
        let (lo, hi) = a
            .iter()
            .chain(b)
            .fold((u64::MAX, 0), |(l, h), &n| (l.min(n), h.max(n)));
        if spread(lo, hi).is_none_or(|bp| bp > MAX_SPREAD_BP) {
            holds.push(json!(["spread", arm]));
        }
        bounds.push([lo, hi]);
        if i == N - 1 {
            worst = hi;
        } else {
            best = best.min(lo);
        }
    }
    if !gain(best, worst) {
        holds.push(json!(["gain"]));
    }
    let first = pair
        .map(|r| *r.first[..N - 1].iter().min().unwrap())
        .into_iter()
        .min()
        .unwrap();
    let start = pair.map(|r| r.first[N - 1].checked_add(r.prove));
    if !start.iter().all(|n| n.is_some_and(|v| v <= first)) {
        holds.push(json!(["first"]));
    }
    let speed = holds.is_empty() && worst <= bounds[0][0] / 1000;
    json!([name, bounds, [first, start], holds, speed])
}

fn report(records: [Record; 2], graph: &str, platform: &Value, mode: &str) -> Result<Value> {
    let [a, b] = records.each_ref().map(|r| &r.build);
    for r in &records {
        super::super::image::verify_object(&r.build, &r.origin[0])?;
    }
    let builds = [stamp(a, false)?, stamp(b, false)?];
    let sizes = records.each_ref().map(|record| record.image);
    let mut drift = vec![];
    let parts = super::super::image::drift(a, b, sizes, &mut drift)?;
    let observed = a.get(4).is_some() && b.get(4).is_some();
    let outcomes: Vec<Value> = if mode == "floor" {
        checkpoint::NAMES
            .iter()
            .enumerate()
            .map(|(i, name)| {
                compare_arms(
                    name,
                    &checkpoint::ARMS,
                    records.each_ref().map(|r| &r.floor[i]),
                    drift.is_empty(),
                )
            })
            .collect()
    } else if mode == "order" {
        vec![compare_arms(
            "ordered",
            &discovery::order::ARMS,
            records.each_ref().map(|r| &r.order),
            drift.is_empty(),
        )]
    } else {
        NAMES
            .iter()
            .enumerate()
            .map(|(i, name)| {
                verdict(
                    name,
                    [&records[0].cases[i], &records[1].cases[i]],
                    drift.is_empty(),
                )
            })
            .collect()
    };
    let eligible = outcomes.iter().all(|row| row[3] == json!([]));
    let (feature, arms, first, candidate, scope) = if mode == "floor" {
        (
            "wtn-zyme#checkpoint.program",
            checkpoint::ARMS.as_slice(),
            "first_min_vs_folded_first_ns",
            "checkpoint::folded",
            "prepared_counters_window_locked_compare",
        )
    } else if mode == "order" {
        (
            "wtn-zyme#reward.discovery_order",
            discovery::order::ARMS.as_slice(),
            "first_min_vs_indexed_first_ns",
            "Discovery::order_indexed",
            "synthetic_history_load_and_ordered_projection",
        )
    } else {
        (
            "wtn-zyme#reward.review_batch",
            ARMS.as_slice(),
            "first_min_vs_prove_plus_first_ns",
            "Plan::projector",
            "prepared_projection_only",
        )
    };
    let mut summary = json!({
        "v":3,"feature":feature,"graph":graph,"platform":platform,
        "image_B":sizes,"ci_image_limit_B":IMAGE_LIMIT,
        "build_fields":["executable","recipe","host"],"builds":builds,"drift":drift,
        "origins":records.map(|s|s.origin),"arms":arms,"n":ROWS,"pairs_per_run":PAIRS,
        "limit_bp":MAX_SPREAD_BP,"fields":["case","min_max_ns",first,"hold","speed_1000x"],
        "rows":outcomes,"candidate":eligible.then_some(candidate),
        "scope":scope,"peak_increment_B":0,"rss":null,"memory_1000x":null,
        "dispatch":false,"promote":false,"retry":false,"authority":[]
    });
    if let Some(names) = parts {
        summary["image_parts"] = json!(names);
    }
    if observed {
        summary["compiler_object_match"] = json!(!drift.contains(&"compiler_object"));
    }
    require(serde_json::to_vec(&summary)?.len() <= 3072, "review_budget")?;
    Ok(summary)
}

fn page(out: Value, pin: Option<&str>) -> Result<Value> {
    let key = hash(&serde_json::to_vec(&out)?);
    if let Some(want) = pin {
        require(key == want, "review_changed")?;
        return Ok(out);
    }
    let rows = out["rows"].as_array().ok_or("review_cases")?;
    let hold = out["drift"]
        .get(0)
        .map(|field| json!(["build", [field]]))
        .or_else(|| {
            rows.iter()
                .find_map(|row| row[3].get(0).map(|first| json!([row[0], first])))
        });
    let (mode, scope) = if out["feature"] == "wtn-zyme#checkpoint.program" {
        ("floor", "prepared_predicates")
    } else if out["feature"] == "wtn-zyme#reward.discovery_order" {
        ("order", "synthetic_order")
    } else {
        ("pair", "prepared_only")
    };
    let p = json!({"candidate":out["candidate"],"hold":hold,"next":[12,11,mode,key],
      "scope":scope,"dispatch":false,"promote":false,"retry":false,"authority":[]});
    require(serde_json::to_vec(&p)?.len() < 256, "review_page")?;
    Ok(p)
}

pub(super) fn select(args: &[String], mode: &str) -> Result<bool> {
    let pin = match args {
        [] => None,
        [s] if crate::record::digest(&json!(s)) => Some(s.as_str()),
        _ => return Err("review_pin".into()),
    };
    let (g, records) = repeat::online(collect)?;
    remote::verify_sources(&g, POLICY)?;
    current(&records)?;
    let origin = g.ledger.as_ref().ok_or("review_ledger")?;
    let graph = &g.review.as_ref().ok_or("review_origin")?.source;
    let out = page(report(records, graph, &origin[0][2], mode)?, pin)?;
    println!("{out}");
    Ok(true)
}

fn current(records: &[Record; 2]) -> Result<()> {
    require(
        records.iter().all(|r| r.build.get(4).is_some()),
        "review_object_missing",
    )
}

#[cfg(test)]
mod tests;
