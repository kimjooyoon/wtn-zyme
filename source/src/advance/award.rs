use super::*;
mod series;
use series::*;

pub(super) const FILE: &str = "review-cost.json";

fn inspect_case(i: usize, v: &Value, k: &mut wtn_zyme::Kernel<'_>) -> Result<Value> {
    let input: Vec<_> = (0..ROWS).map(|r| row(i, r as u64)).collect();
    let expected: Vec<_> = input.iter().copied().map(original).collect();
    let mut actual = vec![0; ROWS];
    k.batch(input.as_flattened(), &mut actual)
        .map_err(|_| "review_kernel")?;
    require(actual == expected, "review_output")?;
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
    require(
        v.as_object().is_some_and(|o| o.len() == 13)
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
    Ok(json!([
        NAMES[i],
        stats.map(|a| a[1]),
        peak,
        speed_target(stats)
    ]))
}

fn inspect(raw: &[u8], origin: &Value) -> Result<Value> {
    let v = crate::record::record(raw)?;
    let spec = spec();
    require(
        *origin == v["origin"] && v == report(origin.clone(), v["cases"].clone(), &spec),
        "review_identity",
    )?;
    let ir: Vec<u8> = serde_json::from_value(spec["ir"].clone())?;
    let plan = wtn_zyme::compile(&ir).map_err(|_| "review_compile")?;
    let mut k = plan.kernel().map_err(|_| "review_kernel")?;
    let cases = v["cases"].as_array().ok_or("review_rows")?;
    require(cases.len() == NAMES.len(), "review_cases")?;
    let rows = cases
        .iter()
        .enumerate()
        .map(|(i, c)| inspect_case(i, c, &mut k))
        .collect::<Result<Vec<_>>>()?;
    Ok(
        json!({"feature":v["feature"],"wtn":v["wtn"],"sha256":hash(raw),
        "n":ROWS,"pairs":PAIRS,"arms":v["arms"],"scope":v["scope"],
        "fields":["case","p95_ns","peak_increment_B","p95_1000x_kernel_batch"],"rows":rows,
        "memory_1000x":null,"authority":[],"retry":false,"promote":false}),
    )
}

pub(super) fn verify(run: &Run, files: &Bytes, present: bool) -> Result<Option<Value>> {
    match (files.get(FILE), present) {
        (None, false) => Ok(None),
        (Some(raw), true) => inspect(raw, &json!([run.sha, run.id, run.attempt])).map(Some),
        _ => Err("review_evidence".into()),
    }
}

pub(super) fn entry(args: &[String]) -> Result<bool> {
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
    fn the_verdict_is_recomputed_from_original_inputs_and_raw_samples() {
        let cases = NAMES
            .iter()
            .enumerate()
            .map(|(i, name)| {
                let input: Vec<_> = (0..ROWS).map(|r| row(i, r as u64)).collect();
                let expected: Vec<_> = input.iter().copied().map(original).collect();
                let samples = [[1000; PAIRS], [10; PAIRS], [2; PAIRS]];
                json!({
                    "case":name,"rows":ROWS,"nonzero":expected.iter().filter(|&&x|x!=0).count(),
                    "input_sha256":digest(&serde_json::to_vec(&input).unwrap()),
                    "output_sha256":digest(&serde_json::to_vec(&expected).unwrap()),
                    "samples_ns":samples,"ns":samples.map(quantiles),"peak_increment_B":[0,0,0],
                    "p95_1000x":[false,false],"memory_1000x":null,
                    "compile_both_ns_peak_held":[1,2,1],"first_ns":[1000,10,2],
                    "warmup_zyme_ns_peak_held":[[10,0,0],[2,1,1]]
                })
            })
            .collect::<Vec<_>>();
        let origin = json!(["synthetic", 1, 2]);
        let raw = report(origin.clone(), json!(cases), &spec());
        let check = |v: &Value| inspect(&serde_json::to_vec(v).unwrap(), &origin);
        assert!(check(&raw).is_ok());
        let mut changed = raw.clone();
        changed["cases"][0]["samples_ns"][0][0] = json!(2000);
        assert!(check(&changed).is_err());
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
