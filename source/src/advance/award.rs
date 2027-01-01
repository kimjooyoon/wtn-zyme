use super::{Bytes, Run, archive, load, remote, require};
use crate::{Result, Value, hash, json};
mod checkpoint;
mod choice;
mod discovery;
mod series;
use series::*;

fn inspect_case(
    i: usize,
    v: &Value,
    k: &mut wtn_zyme::Kernel<'_>,
    fused: &mut wtn_zyme::Projector<'_>,
) -> Result<(Value, Value)> {
    let input: Vec<_> = (0..ROWS).map(|r| row(i, r as u64)).collect();
    let expected: Vec<_> = input.iter().copied().map(original).collect();
    let mut actual = vec![0; ROWS];
    k.batch(input.as_flattened(), &mut actual)
        .map_err(|_| "review_kernel")?;
    require(actual == expected, "review_output")?;
    actual.fill(u64::MAX - 2);
    fused
        .batch(input.as_flattened(), &mut actual)
        .map_err(|_| "projector_batch")?;
    require(actual == expected, "projector_output")?;
    let samples: [[u64; PAIRS]; 3] = serde_json::from_value(v["samples_ns"].clone())?;
    let prep: [u64; 3] = serde_json::from_value(v["compile_both_ns_peak_held"].clone())?;
    let first: [u64; 3] = serde_json::from_value(v["first_ns"].clone())?;
    let warm: [[u64; 3]; 2] = serde_json::from_value(v["warmup_zyme_ns_peak_held"].clone())?;
    let peak: [u64; 3] = serde_json::from_value(v["peak_increment_B"].clone())?;
    require(
        samples.iter().flatten().all(|&n| n > 0)
            && !first.contains(&0)
            && prep[0] > 0
            && prep[1] >= prep[2]
            && prep[2] > 0
            && warm
                .iter()
                .zip(&first[1..])
                .all(|(a, t)| a[0] == *t && a[1] >= a[2])
            && peak[0] == 0,
        "review_costs",
    )?;
    let stats = samples.map(quantiles);
    let p = &v["projector"];
    let timing: [u64; PAIRS] = serde_json::from_value(p["samples_ns"].clone())?;
    let measured = quantiles(timing);
    let decision = compare(stats, measured);
    require(
        p.as_object().is_some_and(|o| o.len() == 7)
            && measured[0] > 0
            && !timing.contains(&0)
            && p["ns"] == json!(measured)
            && p["decision"] == decision
            && p["prove_ns"].as_u64().is_some_and(|t| t > 0)
            && p["first_ns"].as_u64().is_some_and(|t| t > 0)
            && p["prove_peak_B"] == 0
            && p["peak_increment_B"] == 0,
        "projector_measure",
    )?;
    require(
        v.as_object().is_some_and(|o| o.len() == 14)
            && v["case"] == NAMES[i]
            && v["rows"] == ROWS
            && v["input_sha256"] == digest(&serde_json::to_vec(&input)?)
            && v["output_sha256"] == digest(&serde_json::to_vec(&expected)?)
            && v["nonzero"] == expected.iter().filter(|&&x| x != 0).count()
            && v["ns"] == json!(stats)
            && v["p95_1000x"] == json!(speed_target(stats))
            && v.get("memory_1000x") == Some(&Value::Null),
        "review_projection",
    )?;
    Ok((
        json!([NAMES[i], stats.map(|a| a[1]), peak, speed_target(stats)]),
        json!([NAMES[i], measured, p["prove_ns"], p["first_ns"], decision]),
    ))
}

fn stamp(build: &Value, local: bool) -> Result<Value> {
    let [image, recipe, parts, fields @ ..] = build.as_array().ok_or("review_build")?.as_slice()
    else {
        return Err("review_build".into());
    };
    match fields {
        [] => (),
        [profile] | [profile, _] if !local => super::image::check(profile)?,
        _ => return Err("review_build".into()),
    }
    require(crate::record::digest(image), "review_image")?;
    if local {
        require(recipe.is_null() && parts.is_null(), "review_local")?;
        return Ok(build.clone());
    }
    require(
        crate::record::digest(recipe)
            && parts.as_array().is_some_and(|a| {
                a.len() == 7
                    && a[..6].iter().all(crate::record::digest)
                    && a[6] == "-Ctarget-cpu=native"
            }),
        "review_profile",
    )?;
    Ok(json!([image, recipe, hash(&serde_json::to_vec(parts)?)]))
}

fn preview(spec: &Value, page: &Value) -> Result<()> {
    let data = &page[1]["data"];
    require(
        page[0] == 63
            && page[1]["fault"].is_null()
            && page[1]["next"].is_null()
            && data.as_array().is_some_and(|rows| rows.len() == 1)
            && data[0]["authority"] == "none"
            && data[0]["dispatch"] == false
            && data[0]["preview"] == *spec
            && spec["authority"] == json!([])
            && spec["validates"] == json!([])
            && spec["retry"] == false,
        "review_preview",
    )
}

fn validate_order(v: &Value) -> Result<Value> {
    let trial = discovery::order::Trial::new().ok_or("order_wtn")?;
    trial.check().ok_or("order_output")?;
    let samples: [[u64; PAIRS]; 3] = serde_json::from_value(v["samples_ns"].clone())?;
    let first: [u64; 3] = serde_json::from_value(v["first_ns"].clone())?;
    let peak: [u64; 3] = serde_json::from_value(v["peak_increment_B"].clone())?;
    require(
        !first.contains(&0)
            && peak == [0; 3]
            && samples.iter().flatten().all(|&n| n > 0)
            && *v == trial.record(first, peak, samples),
        "order_replay",
    )?;
    let mut summary = v.clone();
    summary
        .as_object_mut()
        .ok_or("order_record")?
        .remove("samples_ns");
    Ok(summary)
}

fn validate_discovery(v: &Value) -> Result<Value> {
    use discovery::{Case, HISTORY};
    require(
        discovery::original::pinned()
            && *v == discovery::report(v["cases"].clone(), v["order"].clone()),
        "discovery_spec",
    )?;
    let ir = wtn_zyme::discovery_ir();
    let page = wtn_zyme::Agent::open(None)
        .and_then(|mut a| a.request(&json!([63, ["run", "discovery_ir", [1]], 2048])))
        .map_err(|_| "discovery_ir")?;
    preview(&ir, &page)?;
    let cases = v["cases"].as_array().ok_or("discovery_cases")?;
    require(cases.len() == HISTORY.len(), "discovery_length")?;
    let mut rows = vec![];
    for (c, n) in cases.iter().zip(HISTORY) {
        let setup: [[u64; 3]; 3] = serde_json::from_value(c["prepare_ns_peak_held"].clone())?;
        let first: [u64; 3] = serde_json::from_value(c["first_ns"].clone())?;
        let peak: [u64; 3] = serde_json::from_value(c["peak_increment_B"].clone())?;
        let samples: [[u64; PAIRS]; 3] = serde_json::from_value(c["samples_ns"].clone())?;
        require(
            setup.iter().all(|[ns, p, h]| *ns > 0 && p >= h)
                && setup[0][1..] == [0, 0]
                && setup[1][2] > 0
                && setup[2][1..] == [0, 0]
                && peak == [0, 0, 0]
                && !first.contains(&0)
                && samples.iter().flatten().all(|&t| t > 0),
            "discovery_costs",
        )?;
        let case = Case::new(n).ok_or("discovery_wtn")?;
        case.check().ok_or("discovery_mismatch")?;
        require(
            *c == case.record(setup, first, peak, samples),
            "discovery_replay",
        )?;
        rows.push(json!([
            n,
            c["count_by_decision"],
            setup,
            first,
            c["ns"],
            peak,
            c["p95_1000x"]
        ]));
    }
    Ok(
        json!({"feature":v["feature"],"scope":v["scope"],"wtn":v["wtn"],"arms":v["arms"],
        "fields":["history","hold_prior_limit_would_record","prepare_ns_peak_held","first_ns","p50_p95_max_ns","peak_increment_B","p95_1000x"],
        "order":validate_order(&v["order"])?,
        "rows":rows,"memory_1000x":null,"authority":[],"retry":false,"promote":false}),
    )
}

fn verify_checkpoint(v: &Value) -> Result<Value> {
    fn case<const N: usize>(rule: checkpoint::Trial<N>, row: &Value) -> Result<Value>
    where
        [u64; N]: checkpoint::Rule,
    {
        let first = serde_json::from_value(row["first_ns"].clone())?;
        let peak = serde_json::from_value(row["peak_increment_B"].clone())?;
        let samples = serde_json::from_value(row["samples_ns"].clone())?;
        let actual = rule
            .record(first, peak, samples)
            .ok_or("checkpoint_replay")?;
        require(*row == actual, "checkpoint_case")?;
        let mut summary = actual;
        summary
            .as_object_mut()
            .ok_or("checkpoint_case")?
            .remove("samples_ns");
        Ok(summary)
    }
    let cases = &v["cases"];
    require(
        cases
            .as_array()
            .is_some_and(|r| r.len() == checkpoint::NAMES.len())
            && checkpoint::report(cases.clone()).as_ref() == Some(v),
        "checkpoint_report",
    )?;
    let page = wtn_zyme::Agent::open(None)
        .and_then(|mut a| a.request(&json!([63, ["run", "pq_ir", [1]], 2048])))
        .map_err(|_| "checkpoint_task")?;
    preview(&wtn_zyme::checkpoint::ir(), &page)?;
    let page = wtn_zyme::Agent::open(None)
        .and_then(|mut a| a.request(&json!([63, ["run", "pq_floor_ir", [1]], 2048])))
        .map_err(|_| "floor_task")?;
    preview(&wtn_zyme::floor::ir(), &page)?;
    let mut out = v.clone();
    out["cases"] = json!([
        case(checkpoint::counters(), &cases[0])?,
        case(checkpoint::timing(), &cases[1])?,
        case(checkpoint::locked(), &cases[2])?
    ]);
    Ok(out)
}

fn inspect(raw: &[u8], origin: &Value) -> Result<Value> {
    let v = crate::record::record(raw)?;
    let spec = spec();
    let page = wtn_zyme::Agent::open(None)
        .and_then(|mut a| a.request(&json!([63, ["run", "review_ir", [1]], 1024])))
        .map_err(|_| "review_task")?;
    preview(&spec, &page)?;
    let build = stamp(&v["build"], origin.is_null())?;
    super::image::verify_object(&v["build"], origin)?;
    let limit = if origin.is_null() {
        32 << 20
    } else {
        IMAGE_LIMIT
    };
    let image = v["image_B"]
        .as_u64()
        .filter(|n| (1..=limit).contains(n))
        .ok_or("review_image_bytes")?;
    require(
        v["build"].get(3).is_none_or(|p| p[2] == image)
            && *origin == v["origin"]
            && v == report(
                origin.clone(),
                v["cases"].clone(),
                &spec,
                &v["build"],
                image,
                v["discovery"].clone(),
                v["checkpoint"].clone(),
            ),
        "review_identity",
    )?;
    let ir: Vec<u8> = serde_json::from_value(spec["ir"].clone())?;
    let plan = wtn_zyme::compile(&ir).map_err(|_| "review_compile")?;
    let mut k = plan.kernel().map_err(|_| "review_kernel")?;
    let mut fused = plan.projector().map_err(|_| "projector")?;
    require(fused.fused(), "projector_generic")?;
    let cases = v["cases"].as_array().ok_or("review_rows")?;
    require(cases.len() == NAMES.len(), "review_cases")?;
    let (rows, projected): (Vec<_>, Vec<_>) = cases
        .iter()
        .enumerate()
        .map(|(i, c)| inspect_case(i, c, &mut k, &mut fused))
        .collect::<Result<Vec<_>>>()?
        .into_iter()
        .unzip();
    let mut summary = json!({"feature":v["feature"],"wtn":v["wtn"],"sha256":hash(raw),"build":build,
        "discovery":validate_discovery(&v["discovery"])?,
        "checkpoint":verify_checkpoint(&v["checkpoint"])?,
        "image_B":image,"ci_image_limit_B":IMAGE_LIMIT,
        "n":ROWS,"pairs":PAIRS,"arms":v["arms"],"scope":v["scope"],
        "fields":["case","p95_ns","peak_increment_B","p95_1000x_kernel_batch"],"rows":rows,
        "projector":{"feature":v["projector"][0],"columns":["case","p50_p95_max_ns","prove_ns","first_ns","decision"],
            "peak_increment_B":0,"prove_peak_B":0,"rows":projected},
        "memory_1000x":null,"authority":[],"retry":false,"promote":false});
    if v["build"][4][0] == 2 {
        summary["compiler"] = v["build"][4].clone();
    }
    Ok(summary)
}

fn bind(summary: &Value, pins: Option<[String; 2]>) -> Result<()> {
    let [host, recipe] = pins.ok_or("review_no_host")?;
    require(
        summary["build"][2] == host && summary["build"][1] == recipe,
        "review_host",
    )
}

pub(super) fn verify(
    run: &Run,
    files: &Bytes,
    present: bool,
    traced: bool,
    pins: Option<[String; 2]>,
) -> Result<Option<Value>> {
    match (files.get(archive::AWARD), present) {
        (None, false) if !traced => Ok(None),
        (Some(raw), true) => {
            let summary = inspect(raw, &json!([run.sha, run.id, run.attempt]))?;
            require(
                (summary["compiler"][0] == 2) == traced,
                "review_trace_scope",
            )?;
            bind(&summary, pins)?;
            Ok(Some(summary))
        }
        _ => Err("review_evidence".into()),
    }
}

pub(super) fn entry(args: &[String]) -> Result<bool> {
    if let [mode, tail @ ..] = args
        && matches!(mode.as_str(), "pair" | "order" | "floor")
    {
        return choice::select(tail, mode);
    }
    if args == ["-"] {
        use std::io::Read;
        let mut input = Vec::new();
        std::io::stdin()
            .lock()
            .take(REPORT_LIMIT as u64 + 1)
            .read_to_end(&mut input)?;
        require(input.len() <= REPORT_LIMIT, "review_input")?;
        let summary = inspect(&input, &Value::Null)?;
        println!(
            "{}",
            json!({"source":null, "artifact":null, "award":summary})
        );
        return Ok(true);
    }
    let [lane, sha, id] = args else {
        return Err("args".into());
    };
    let n = id.parse::<u64>()?;
    require(
        matches!(lane.as_str(), "0" | "1")
            && crate::span::revision(sha)
            && n != 0
            && n.to_string() == *id,
        "review_ref",
    )?;
    let lane: usize = lane.parse()?;
    require(remote::refs()?[lane] == *sha, "review_head")?;
    let run = Run::exact(lane, sha, n)?;
    let proof = load(&run)?;
    let summary = proof.controls.get("award").ok_or("review_missing")?;
    let current = Run::exact(lane, sha, n)?;
    require(
        current.attempt == run.attempt
            && current.state == "success"
            && remote::refs()?[lane] == *sha,
        "review_changed",
    )?;
    println!(
        "{}",
        json!({"source":run.source(),"artifact":proof.artifact,"award":summary})
    );
    Ok(true)
}

#[cfg(test)]
mod tests;
