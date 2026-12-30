use super::{
    PAIRS, Result, Row, SUBJECTS, Task, VARIANTS, Value, WARM, check, choice, hash, json, rules,
};

#[cfg(test)]
mod binding_tests;
#[cfg(test)]
mod route_tests;
pub(super) mod wire;

pub(super) fn binding(g: &Value, sha: &str, run: u64, attempt: u64) -> Result<Value> {
    check(
        attempt > 0 && g["ok"] == true && g["hold"] == json!([]),
        "pair_graph",
    )?;
    let mut pins = Vec::new();
    for repo in ["wtn", "lines", "deals", "wtn-zyme"] {
        let id = g["repo"][repo][0].as_str().ok_or("pair_pin")?;
        check(
            id.len() == 40
                && id
                    .bytes()
                    .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase()),
            "pair_pin",
        )?;
        pins.push((repo, id));
    }
    let mut binding = json!({"source":[sha,run,attempt,crate::plan::catalog().anchor],"pins":pins});
    if let Some(push) = crate::change::binding(g)? {
        binding["push"] = push;
    }
    Ok(binding)
}

pub(super) fn select(
    task: &str,
    modes: [u8; 2],
    train: &[Value],
    holdout: &[Value],
) -> Result<Value> {
    check(train.len() == 2 && holdout.len() == 2, "pair_routes")?;
    let mut qualified = Vec::new();
    for (i, v) in train.iter().enumerate() {
        let m = v["candidate"][0][2].as_u64().ok_or("pair_p95")?;
        let peak = v["candidate"][1][4].as_u64().ok_or("pair_peak")?;
        if v["eligible"] == true {
            qualified.push((m, peak, modes[i], i));
        }
    }
    let mut selected = None;
    let status = if let Some((_, _, mode, i)) = qualified.into_iter().min() {
        if holdout[i]["eligible"] == true {
            selected = Some(mode);
            "validated"
        } else {
            "holdout"
        }
    } else {
        "training"
    };
    Ok(json!({"task":task,"modes":modes,"selected":selected,
        "fallback":"wtn","decision":status,"dispatch":false}))
}

fn route(measures: &[Value], read: usize) -> Result<Value> {
    let start = read * 2;
    let h = VARIANTS.len() + start;
    select(
        ["add", "snapshot"][read],
        [VARIANTS[start], VARIANTS[start + 1]],
        measures.get(start..start + 2).ok_or("pair_point")?,
        measures.get(h..h + 2).ok_or("pair_holdout")?,
    )
}

pub(super) fn identity(t: &Task, mode: u8) -> Value {
    let (input, output) = t.io(mode);
    json!([
        mode,
        input.len(),
        hash(input),
        output.len(),
        hash(output),
        hash(&t.batch)
    ])
}

fn layout(raw: &Value) -> Result<()> {
    let fields = raw.as_object().ok_or("pair_controls")?;
    for key in ["bins", "samples", "rejected", "winners"] {
        check(fields.contains_key(key), "pair_controls")?;
    }
    let mut expected = 4;
    for (child, parent, reason) in [
        ("review", "bins", "pair_bins"),
        ("meter", "review", "pair_meter"),
        ("gather", "meter", "gather_parent"),
        ("paired", "gather", "trial_seal"),
        ("seal", "paired", "trial_seal"),
        ("flights", "seal", "flight_parent"),
        ("close", "flights", "close_parent"),
        ("scale", "close", "scale_parent"),
        ("scatter", "scale", "scatter_parent"),
        ("fused", "scatter", "fused_parent"),
        ("epochs", "fused", "epochs_parent"),
        ("columns", "epochs", "columns_parent"),
        ("phase", "columns", "phase_parent"),
        ("restore", "phase", "restore_parent"),
        ("cover", "restore", "cover_parent"),
    ] {
        if fields.contains_key(child) {
            check(fields.contains_key(parent), reason)?;
            expected += 1;
        }
    }
    check(
        fields.contains_key("review") == fields.contains_key("meter"),
        "pair_meter",
    )?;
    check(
        fields.contains_key("paired") == fields.contains_key("seal"),
        "trial_seal",
    )?;
    check(fields.len() == expected, "pair_controls")
}

pub(super) fn check_meter(row: &Value) -> Result<()> {
    let [method, exe, pair] = row.as_array().ok_or("pair_meter")?.as_slice() else {
        return Err("pair_meter".into());
    };
    let [a, b]: [u64; 2] = serde_json::from_value(pair.clone())?;
    check(
        method == "wait4_child_ns_B"
            && crate::record::digest(exe)
            && a > 0
            && b.saturating_sub(a) >= 8 << 20,
        "pair_meter_probe",
    )
}

pub(super) fn issue(binding: &Value, platform: &str, raw: &Value) -> Result<Value> {
    check(
        matches!(platform, "arm64_apple" | "arm64_linux"),
        "pair_host",
    )?;
    let bins = raw["bins"].as_array().ok_or("pair_bins")?;
    layout(raw)?;
    if let Some(review) = raw.get("review") {
        check(
            review == &super::review::collect(None)?,
            "pair_review_replay",
        )?;
        check_meter(&raw["meter"])?;
    }
    let gather = raw.get("gather").map(super::gather::replay).transpose()?;
    if let Some(series) = raw.get("paired") {
        check(
            raw["gather"]["trace"] == 1
                && raw["seal"] == super::trials::seal(binding, platform, raw)?,
            "trial_seal",
        )?;
        super::review::paired::replay(series)?;
    }
    if let Some(r) = raw.get("flights") {
        super::review::flights::verify(r)?;
    }
    if let Some(r) = raw.get("close") {
        super::review::close::verify(r)?;
    }
    if let Some(r) = raw.get("epochs") {
        super::epochs::verify(r)?;
    }
    if let Some(c) = raw.get("columns") {
        super::columns::verify(c, binding)?;
    }
    let restore = raw.get("restore").map(super::restore::verify).transpose()?;
    check(
        bins.len() == 2
            && bins[0] != bins[1]
            && bins.iter().all(crate::record::digest)
            && raw["rejected"] == json!([2, 22, 22])
            && raw["winners"] == json!([1, 1]),
        "pair_controls",
    )?;
    let samples = raw["samples"].as_array().ok_or("pair_rows")?;
    check(
        samples.len() == SUBJECTS.len() * VARIANTS.len(),
        "pair_count",
    )?;
    let mut measures = Vec::new();
    let mut subjects = Vec::new();
    for (s, subject) in SUBJECTS.into_iter().enumerate() {
        let t = Task::new(subject)?;
        for (i, mode) in VARIANTS.into_iter().enumerate() {
            let series = &samples[s * VARIANTS.len() + i];
            check(
                series.as_array().is_some_and(|v| v.len() == PAIRS),
                "pair_repeats",
            )?;
            let rows: Vec<Row> = serde_json::from_value(series.clone())?;
            measures.push(choice::assess(&rows).ok_or("pair_measure")?);
            subjects.push(identity(&t, mode));
        }
    }
    let picks = [route(&measures, 0)?, route(&measures, 1)?];
    let mut result = json!({"v":1,"binding":binding,"platform":platform,"profile":"release","warmup":WARM,
        "cache":"warm_files_cold_process","boundary":"spawn_through_exit_with_io",
        "scope":"unsigned_exact_numeric_synthetic_empty_root","corpora":SUBJECTS,
        "subject_fields":["mode","stdin_B","stdin_sha256","stdout_B","stdout_sha256","ledger_sha256"],
        "row_fields":["index","candidate_first","wtn_ns","wtn_peak_B","zyme_ns","zyme_peak_B"],
        "subjects":subjects,"raw":raw,"measures":measures,"routes":picks,
        "proofs":rules::proofs(),"observed":[[50,"rejected_state_changes",0,"B"]],
        "dispatch":false,"promote":false,"authority":[]});
    if let Some(r) = raw.get("cover") {
        result["cover"] = super::cover::verify(r)?.into();
    }
    if let Some(pages) = restore {
        result["restore"] = pages.into();
    }
    if let Some(report) = gather {
        result["gather"] = report;
    }
    if let Some(scale) = raw.get("scale") {
        let run = binding["source"][1].as_u64().ok_or("scale_run")?;
        result["scale"] = super::scale::replay(scale, &measures, run)?.into();
        if super::original::present(&scale[0]) {
            let raw = scale[0]
                .as_array()
                .and_then(|a| a.last())
                .ok_or("original_missing")?;
            let mut row =
                super::original::verify(raw, &binding["pins"][0][1], &bins[0], platform, run)?;
            super::original::bind(&mut row, binding)?;
            result["scale"]
                .as_array_mut()
                .ok_or("scale_rows")?
                .push(row);
        }
        if raw.get("scatter").is_some() {
            result["scatter"] = super::scatter::replay(raw, &result["scale"])?.into();
            if let Some(series) = raw.get("fused") {
                result["fused"] = super::fused::replay(series)?.into();
            }
        }
    }
    if let Some(p) = raw.get("phase") {
        if let Some(layout) = p.get(4) {
            check(layout[1] == raw["columns"][5][0], "layout_allocator")?;
        }
        super::phase::replay(p)?;
    }
    Ok(result)
}

pub(super) fn verify(binding: &Value, v: &Value) -> Result<()> {
    let expected = issue(
        binding,
        v["platform"].as_str().ok_or("pair_host")?,
        &v["raw"],
    )?;
    check(*v == expected, "pair_mismatch")
}

pub(super) fn samples(binding: &Value) -> Value {
    json!([
        binding["source"],
        [[50, "rejected_state_changes", 0, "B"]],
        []
    ])
}

pub(super) fn page(v: &Value, sha: &str) -> Result<Value> {
    let mut rows = vec![
        json!(["source", v["binding"]["source"], v["platform"], sha]),
        json!(["pins", v["binding"]["pins"]]),
        json!(["routes", v["routes"]]),
        json!([
            "corpora",
            v["corpora"],
            "rejected",
            v["raw"]["rejected"],
            "writers",
            8,
            "winners",
            v["raw"]["winners"]
        ]),
        json!([
            "fields",
            "corpus",
            "mode",
            "p50_ns",
            "peak_B",
            "floor_milli",
            "stable_gain",
            "1000x",
            "hold"
        ]),
    ];
    for (i, m) in v["measures"]
        .as_array()
        .ok_or("pair_measures")?
        .iter()
        .enumerate()
    {
        let a = &m["baseline"];
        let b = &m["candidate"];
        rows.push(json!([
            i / VARIANTS.len(),
            VARIANTS[i % VARIANTS.len()],
            [a[0][1], b[0][1]],
            [a[1][4], b[1][4]],
            m["ratio_milli"],
            m["eligible"],
            [m["speed_1000x"], m["memory_1000x"]],
            m["reasons"]
        ]));
    }
    if let Some(review) = v["raw"].get("review") {
        rows.push(json!(["meter", v["raw"]["meter"], "touch_MiB", [2, 18]]));
        rows.push(super::review::page(review)?);
    }
    if let Some(report) = v.get("gather") {
        rows.extend(super::gather::pages(report)?);
    }
    if let Some(pages) = v.get("cover") {
        rows.extend(pages.as_array().ok_or("cover_pages")?.iter().cloned());
    }
    if let Some(pages) = v.get("restore") {
        rows.extend(pages.as_array().ok_or("restore_pages")?.iter().cloned());
    }
    if let Some(pages) = v.get("scale") {
        rows.extend(pages.as_array().ok_or("scale_pages")?.iter().cloned());
    }
    if let Some(pages) = v.get("scatter") {
        rows.extend(pages.as_array().ok_or("scatter_pages")?.iter().cloned());
    }
    if let Some(pages) = v.get("fused") {
        rows.extend(pages.as_array().ok_or("fused_pages")?.iter().cloned());
    }
    if let Some(series) = v["raw"].get("phase") {
        rows.extend(super::phase::replay(series)?);
    }
    if let Some(c) = v["raw"].get("columns") {
        rows.extend(super::columns::pages(c)?);
    }
    Ok(rows.into())
}
