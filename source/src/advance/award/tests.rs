use super::*;

#[test]
fn graph_requires_its_exact_compiler_receipt_generation() -> Result<()> {
    let run = Run {
        lane: 0,
        sha: "a".repeat(40),
        id: 91,
        attempt: 1,
        repo: 9,
        state: "success".into(),
    };
    let origin = run.source();
    let mut v = fixture(&origin);
    with_parts(&mut v["build"]);
    let pins = [hash(&serde_json::to_vec(&v["build"][2])?), "b".repeat(64)];
    let replay = |raw: &Value, traced| -> Result<Value> {
        let mut files = Bytes::new();
        files.insert(archive::AWARD.into(), serde_json::to_vec(raw)?);
        Ok(verify(&run, &files, true, traced, Some(pins.clone()))?.unwrap())
    };
    assert!(replay(&v, true).is_err());
    with_object(&mut v["build"], &origin, "c");
    assert!(replay(&v, false).is_err());
    assert_eq!(replay(&v, true)?["compiler"], v["build"][4]);
    let seal = super::super::image::binding(&v["build"], &origin, 1024, &v["build"][4][2])?;
    v["build"][4] = json!([1, 1024, "c".repeat(64), seal]);
    assert!(replay(&v, true).is_err());
    assert!(replay(&v, false)?["compiler"].is_null());
    assert!(verify(&run, &Bytes::new(), false, true, None).is_err());
    Ok(())
}

#[test]
fn checkpoint_series_share_one_bounded_receipt_across_readers() {
    let mut sample = fixture(&json!(["f".repeat(40), u64::MAX, u32::MAX]));
    with_parts(&mut sample["build"]);
    let origin = sample["origin"].clone();
    with_object(&mut sample["build"], &origin, "e");
    let n = serde_json::to_vec(&sample).unwrap().len();
    assert!(n + 1 < REPORT_LIMIT);
    assert_eq!(archive::limit(archive::AWARD), Some(REPORT_LIMIT));
    assert_eq!(archive::limit("unknown"), None);
}

pub(super) fn with_object(build: &mut Value, origin: &Value, digit: &str) {
    build.as_array_mut().unwrap().push(Value::Null);
    let inputs = super::super::image::inputs::input_id().unwrap();
    let trace = json!([inputs, [4096, "0".repeat(64)]]);
    super::super::image::attach(build, origin, 1024, json!(digit.repeat(64)), &trace).unwrap();
}

#[test]
fn object_is_bound_to_image_profile_host_and_original_run() -> Result<()> {
    let id = json!(["a".repeat(40), 9, 1]);
    let mut sample = fixture(&id);
    with_parts(&mut sample["build"]);
    with_object(&mut sample["build"], &id, "e");
    let read = |v: &Value| inspect(&serde_json::to_vec(v).unwrap(), &v["origin"]);
    read(&sample)?;
    for (path, value) in [
        ("/origin/0", json!("c".repeat(40))),
        ("/origin/1", json!(10)),
        ("/origin/2", json!(2)),
        ("/build/0", json!("f".repeat(64))),
        ("/build/1", json!("f".repeat(64))),
        ("/build/2/0", json!("f".repeat(64))),
        ("/build/3/3", json!("f".repeat(64))),
        ("/build/4/0", json!(1)),
        ("/build/4/4/0/0", json!(0)),
        ("/build/4/4/0/1", json!("1".repeat(64))),
        ("/build/4/4/1/0", json!(4097)),
        ("/build/4/4/1/1", json!("2".repeat(64))),
        ("/build/4/1", json!(0)),
        ("/build/4/1", json!(1025)),
        ("/build/4/1", json!(u64::MAX)),
        ("/build/4/2", json!("f".repeat(64))),
        ("/build/4/3", json!("e".repeat(64))),
    ] {
        let mut bad = sample.clone();
        *bad.pointer_mut(path).unwrap() = value;
        assert!(read(&bad).is_err(), "{path}");
    }
    Ok(())
}

pub(super) fn with_parts(build: &mut Value) {
    let mut rows = vec![json!([12345, "e".repeat(64)]); 10];
    rows[9][0] = json!(IMAGE_LIMIT - 9 * 12345);
    build
        .as_array_mut()
        .unwrap()
        .push(json!([1, "elf", IMAGE_LIMIT, "a".repeat(64), rows]));
}

#[test]
fn historical_rows_remain_readable_but_section_lengths_are_exact() -> Result<()> {
    let id = json!(["a".repeat(40), 9, 1]);
    let mut sample = fixture(&id);
    let read = |v: &Value| inspect(&serde_json::to_vec(v).unwrap(), &id);
    read(&sample)?;
    with_parts(&mut sample["build"]);
    read(&sample)?;
    for path in ["/build/3/0", "/build/3/2", "/build/3/4/7/1", "/image_B"] {
        let mut bad = sample.clone();
        *bad.pointer_mut(path).unwrap() = json!(4);
        assert!(read(&bad).is_err());
    }
    sample["build"].as_array_mut().unwrap().push(Value::Null);
    assert!(read(&sample).is_err());
    Ok(())
}

#[test]
fn identical_totals_and_counts_do_not_validate_wrong_recipients() {
    let mut t = discovery::order::Trial::new().unwrap();
    t.check().unwrap();
    let words = &mut t.expected[0].0;
    let k = words.iter().position(|a| *a != words[0]).unwrap();
    words.swap(0, k);
    assert!(t.check().is_none());
    let mut c = discovery::Case::new(32).unwrap();
    c.check().unwrap();
    let paid = c.expected.iter().position(|r| r[0] == 3).unwrap();
    let prior = c.expected.iter().position(|r| r[0] == 1).unwrap();
    c.expected.swap(paid, prior);
    assert!(c.check().is_none());
}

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
        discovery::report(
            json!(discovery::HISTORY.map(|n| {
                discovery::Case::new(n).unwrap().record(
                    [[5, 0, 0], [6, 4, 3], [4, 0, 0]],
                    [10, 20, 3],
                    [0, 0, 0],
                    [[5; PAIRS], [7; PAIRS], [2; PAIRS]],
                )
            })),
            discovery::order::Trial::new().unwrap().record(
                [12, 10, 7],
                [0; 3],
                [[11; PAIRS], [9; PAIRS], [6; PAIRS]],
            ),
        ),
        checkpoint::report(json!([
            checkpoint::counters()
                .record([12, 7, 5], [0; 3], [[11; PAIRS], [6; PAIRS], [4; PAIRS]])
                .unwrap(),
            checkpoint::timing()
                .record([13, 8, 6], [0; 3], [[12; PAIRS], [7; PAIRS], [5; PAIRS]])
                .unwrap(),
            checkpoint::locked()
                .record([14, 9, 7], [0; 3], [[13; PAIRS], [8; PAIRS], [6; PAIRS]])
                .unwrap()
        ]))
        .unwrap(),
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
        ("/discovery/program_sha256", Value::Null),
        ("/discovery/index_sha256", Value::Null),
        ("/checkpoint/wtn/2", Value::Null),
        ("/checkpoint/v", json!(2)),
        ("/checkpoint/arms/2", json!("lowered")),
        ("/checkpoint/folded_sha256", Value::Null),
        ("/checkpoint/generator_sha256", Value::Null),
        ("/checkpoint/cases/2/samples_ns/2/30", json!(0)),
        ("/checkpoint/cases/1/peak_increment_B/2", json!(1)),
        ("/checkpoint/cases/0/first_ns/2", json!(0)),
        ("/checkpoint/cases/2/folded_p95_1000x", json!(true)),
        ("/checkpoint/cases/0/counts/0", json!(0)),
        ("/checkpoint/cases/0/samples_ns/1/2", json!(0)),
        (
            "/checkpoint/cases/1/output_sha256",
            raw["checkpoint"]["cases"][0]["output_sha256"].clone(),
        ),
        ("/checkpoint/cases/1/first_ns/1", json!(0)),
        ("/checkpoint/cases/1/peak_increment_B/1", json!(1)),
        ("/checkpoint/cases/1/p95_1000x", json!(true)),
        ("/checkpoint/authority", json!(["install"])),
        ("/checkpoint/floor/wtn/2", Value::Null),
        ("/checkpoint/floor/model_sha256", Value::Null),
        ("/checkpoint/cases/2/width", json!(5)),
        ("/checkpoint/cases/2/counts/4", json!(0)),
        ("/checkpoint/cases/2/peak_increment_B/0", json!(1)),
        ("/discovery/order/output_sha256", Value::Null),
        ("/discovery/order/samples_ns/0/0", json!(0)),
        ("/discovery/order/arms/2", json!("wtn")),
        ("/discovery/order/peak_increment_B/2", json!(1)),
        ("/discovery/order/first_ns/2", json!(0)),
        ("/discovery/order/samples_ns/2/0", json!(0)),
        ("/discovery/order/indexed_p95_1000x", json!(true)),
        ("/discovery/order/counts/0", json!(0)),
        ("/discovery/order/promote", json!(true)),
        ("/discovery/order/model_sha256", Value::Null),
        ("/discovery/order/peak_increment_B/1", json!(1)),
        ("/discovery/cases/0/prepare_ns_peak_held/1/2", json!(0)),
        ("/discovery/cases/0/p95_1000x", json!(true)),
        (
            "/discovery/cases/1/output_sha256",
            raw["discovery"]["cases"][2]["output_sha256"].clone(),
        ),
        ("/discovery/cases/2/samples_ns/0/0", json!(0)),
        ("/discovery/cases/2/peak_increment_B/1", json!(1)),
        ("/discovery/authority", json!(["claim"])),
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
