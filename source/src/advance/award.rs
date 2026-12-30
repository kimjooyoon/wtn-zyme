use super::{Bytes, Run, archive, load, remote, require};
use crate::{Result, Value, hash, json};
mod choice;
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
    let [image, recipe, parts] = build.as_array().ok_or("review_build")?.as_slice() else {
        return Err("review_build".into());
    };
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

fn inspect(raw: &[u8], origin: &Value) -> Result<Value> {
    let v = crate::record::record(raw)?;
    let spec = spec();
    let page = wtn_zyme::Agent::open(None)
        .and_then(|mut a| a.request(&json!([63, ["run", "review_ir", [1]], 1024])))
        .map_err(|_| "review_task")?;
    preview(&spec, &page)?;
    let build = stamp(&v["build"], origin.is_null())?;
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
        *origin == v["origin"]
            && v == report(
                origin.clone(),
                v["cases"].clone(),
                &spec,
                &v["build"],
                image,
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
    Ok(
        json!({"feature":v["feature"],"wtn":v["wtn"],"sha256":hash(raw),"build":build,
        "image_B":image,"ci_image_limit_B":IMAGE_LIMIT,
        "n":ROWS,"pairs":PAIRS,"arms":v["arms"],"scope":v["scope"],
        "fields":["case","p95_ns","peak_increment_B","p95_1000x_kernel_batch"],"rows":rows,
        "projector":{"feature":v["projector"][0],"columns":["case","p50_p95_max_ns","prove_ns","first_ns","decision"],
            "peak_increment_B":0,"prove_peak_B":0,"rows":projected},
        "memory_1000x":null,"authority":[],"retry":false,"promote":false}),
    )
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
    pins: Option<[String; 2]>,
) -> Result<Option<Value>> {
    match (files.get(archive::AWARD), present) {
        (None, false) => Ok(None),
        (Some(raw), true) => {
            let summary = inspect(raw, &json!([run.sha, run.id, run.attempt]))?;
            bind(&summary, pins)?;
            Ok(Some(summary))
        }
        _ => Err("review_evidence".into()),
    }
}

pub(super) fn entry(args: &[String]) -> Result<bool> {
    if let [arg, tail @ ..] = args
        && arg == "pair"
    {
        return choice::entry(tail);
    }
    if args == ["-"] {
        use std::io::Read;
        let mut input = Vec::new();
        std::io::stdin()
            .lock()
            .take(16385)
            .read_to_end(&mut input)?;
        require(input.len() <= 16384, "review_input")?;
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
mod tests {
    use super::*;

    #[test]
    fn meter_must_match_one_complete_read_only_agent_result() {
        let mut agent = wtn_zyme::Agent::open(None).unwrap();
        let request = json!([63, ["run", "review_ir", [1]], 1024]);
        let page = agent.request(&request).unwrap();
        let s = spec();
        preview(&s, &page).unwrap();
        for (key, value) in [
            ("ir", json!([0])),
            ("wtn", json!([])),
            ("authority", json!(["write"])),
            ("validates", json!(["payment"])),
            ("retry", json!(true)),
        ] {
            let mut other = page.clone();
            other[1]["data"][0]["preview"][key] = value;
            assert!(preview(&s, &other).is_err());
            if matches!(key, "authority" | "validates" | "retry") {
                assert!(preview(&other[1]["data"][0]["preview"], &other).is_err());
            }
        }
        for (path, value) in [
            ("/1/data/0/authority", json!("host")),
            ("/1/data/0/dispatch", json!(true)),
            ("/1/data", json!([page[1]["data"][0], page[1]["data"][0]])),
        ] {
            let mut other = page.clone();
            *other.pointer_mut(path).unwrap() = value;
            assert!(preview(&s, &other).is_err());
        }
        for key in ["fault", "next"] {
            let mut other = page.clone();
            other[1][key] = json!(1);
            assert!(preview(&s, &other).is_err());
        }
    }

    pub(super) fn fixture(origin: &Value) -> Value {
        let cases = NAMES
            .iter()
            .enumerate()
            .map(|(i, name)| {
                let input: Vec<_> = (0..ROWS).map(|r| row(i, r as u64)).collect();
                let expected: Vec<_> = input.iter().copied().map(original).collect();
                let samples = [[1000; PAIRS], [10; PAIRS], [2; PAIRS]];
                let extra = [1;PAIRS];
                json!({
                    "case":name,"rows":ROWS,"nonzero":expected.iter().filter(|&&x|x!=0).count(),
                    "input_sha256":digest(&serde_json::to_vec(&input).unwrap()),
                    "output_sha256":digest(&serde_json::to_vec(&expected).unwrap()),
                    "samples_ns":samples,"ns":samples.map(quantiles),"peak_increment_B":[0,0,0],
                    "projector":{"prove_ns":1,"prove_peak_B":0,"first_ns":1,"samples_ns":extra,
                    "ns":quantiles(extra),"peak_increment_B":0,"decision":compare(samples.map(quantiles),quantiles(extra))},
                    "p95_1000x":[false,false],"memory_1000x":null,
                    "compile_both_ns_peak_held":[1,2,1],"first_ns":[1000,10,2],
                    "warmup_zyme_ns_peak_held":[[10,0,0],[2,1,1]]
                })
            })
            .collect::<Vec<_>>();
        report(
            origin.clone(),
            json!(cases),
            &spec(),
            &profile(),
            IMAGE_LIMIT,
        )
    }

    pub(super) fn profile() -> Value {
        let mut components = vec!["c".repeat(64); 6];
        components.push("-Ctarget-cpu=native".into());
        json!(["a".repeat(64), "b".repeat(64), components])
    }

    #[test]
    fn host_and_recipe_must_match_the_independent_ledger_capture() -> Result<()> {
        let v = profile();
        let host = hash(&serde_json::to_vec(&v[2])?);
        let summary = json!({"build":stamp(&v,false)?});
        bind(&summary, Some([host.clone(), "b".repeat(64)]))?;
        for pins in [
            None,
            Some([host.clone(), "a".repeat(64)]),
            Some(["d".repeat(64), "b".repeat(64)]),
        ] {
            assert!(bind(&summary, pins).is_err());
        }
        for ptr in ["/0", "/1", "/2/0", "/2/5", "/2/6", "/2"] {
            let mut bad = v.clone();
            *bad.pointer_mut(ptr).unwrap() = Value::Null;
            assert!(stamp(&bad, false).is_err());
        }
        let local = json!(["a".repeat(64), null, null]);
        assert!(stamp(&local, true).is_ok());
        assert!(stamp(&local, false).is_err());
        assert!(stamp(&v, true).is_err());
        Ok(())
    }

    #[test]
    fn the_verdict_is_recomputed_from_original_inputs_and_raw_samples() {
        let origin = json!(["synthetic", 1, 2]);
        let raw = fixture(&origin);
        let check = |v: &Value| inspect(&serde_json::to_vec(v).unwrap(), &origin);
        assert!(check(&raw).is_ok());
        let mut changed = raw.clone();
        changed["cases"][0]["samples_ns"][0][0] = json!(2000);
        assert!(check(&changed).is_err());
        for (path, replacement) in [
            ("/image_B", json!(0)),
            ("/image_B", json!(IMAGE_LIMIT + 1)),
            ("/ci_image_limit_B", json!(IMAGE_LIMIT + 1)),
            ("/cases/0/projector", Value::Null),
            ("/cases/0/projector/samples_ns/0", json!(0)),
            ("/cases/0/projector/samples_ns/0", json!(9)),
            ("/cases/0/projector/decision/p95_1000x", json!(false)),
            ("/cases/0/projector/decision/promote", json!(true)),
            ("/cases/0/projector/prove_peak_B", json!(1)),
            ("/cases/0/projector/peak_increment_B", json!(1)),
            ("/cases/1/projector/prove_ns", json!(0)),
            ("/projector/1", json!("other")),
            ("/rotation", json!(3)),
        ] {
            let mut v = raw.clone();
            *v.pointer_mut(path).unwrap() = replacement;
            assert!(check(&v).is_err(), "{path}");
        }
        let mut wrong = raw.clone();
        wrong["cases"][0]["p95_1000x"][0] = json!(true);
        assert!(check(&wrong).is_err());
        for path in [
            "/promote",
            "/origin/2",
            "/ir_sha256",
            "/cases/0/nonzero",
            "/cases/0/p95_1000x/1",
            "/cases/0/samples_ns/0/0",
            "/cases/0/peak_increment_B/0",
            "/cases/0/output_sha256",
        ] {
            let mut v = raw.clone();
            *v.pointer_mut(path).unwrap() = json!(true);
            assert!(check(&v).is_err(), "{path}");
        }
    }
}
