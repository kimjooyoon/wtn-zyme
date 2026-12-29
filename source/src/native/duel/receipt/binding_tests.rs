use super::*;

fn inputs() -> (Value, Value) {
    let binding = json!({
        "source":["a".repeat(64),701,2,format!("contract/{}", "b".repeat(64))],
        "pins":[["wtn","1".repeat(40)],["lines","2".repeat(40)],
                ["deals","3".repeat(40)],["wtn-zyme","4".repeat(40)]]
    });
    let series = [8000u64, 6000, 5000, 7000, 8100, 6100, 5100, 7100].map(|t| {
        (0..31u64)
            .map(|i| [i, i % 2, 20_000 + i, 40_000 + i, t + i, 18_000 + i])
            .collect::<Vec<Row>>()
    });
    let raw = json!({
        "bins":["c".repeat(64),"d".repeat(64)],
        "rejected":[2,22,22],"winners":[1,1],
        "samples":series
    });
    (binding, raw)
}

fn altered(original: &Value, path: &str, replacement: Value) -> Value {
    let mut copy = original.clone();
    let field = copy.pointer_mut(path).unwrap();
    assert_ne!(*field, replacement, "{path}");
    *field = replacement;
    copy
}

#[test]
fn paired_recovery_binds_calls_omissions_and_peak_control() {
    let (binding, mut raw) = inputs();
    raw["review"] = super::super::review::collect(None).unwrap();
    raw["meter"] = json!(["wait4_child_ns_B", "e".repeat(64), [4194304, 20971520]]);
    let original = issue(&binding, "arm64_linux", &raw).unwrap();
    verify(&binding, &original).unwrap();
    for (p, v) in [
        ("/review/retry_payment", json!(true)),
        ("/review/rows/0/0/1", json!(31)),
        ("/review/proof", json!("0".repeat(64))),
        ("/meter/2/1", json!(4194304)),
        ("/meter/2/0", json!(0)),
        ("/meter/1", json!("bad")),
    ] {
        assert!(
            issue(&binding, "arm64_linux", &altered(&raw, p, v)).is_err(),
            "{p}"
        );
    }
}

#[test]
fn exact_replay_reconstructs_both_corpora_and_routes() {
    let (binding, raw) = inputs();
    let receipt = issue(&binding, "arm64_apple", &raw).unwrap();
    let bytes = serde_json::to_vec(&receipt).unwrap();
    let replay = crate::record::record(&bytes).unwrap();
    verify(&binding, &replay).unwrap();
    assert_eq!(replay, receipt);
    assert_eq!(replay["binding"], binding);
    assert_eq!(replay["raw"], raw);
    assert_eq!(replay["corpora"], json!([[512, 0], [683, 97]]));
    assert_eq!(replay["subjects"].as_array().unwrap().len(), 8);
    for (i, mode) in [70, 72, 71, 73, 70, 72, 71, 73].into_iter().enumerate() {
        let subject = &replay["subjects"][i];
        assert_eq!(subject[0], mode);
        assert_eq!(subject[5], replay["subjects"][i / 4 * 4][5]);
        if mode % 2 == 0 {
            assert_eq!(subject[2], subject[5]);
        }
        assert_eq!(replay["measures"][i]["pairs"], 31);
    }
    assert_ne!(replay["subjects"][0][5], replay["subjects"][4][5]);
    assert_eq!(
        replay["measures"][1]["candidate"][0],
        json!([6000, 6015, 6029, 6030, 6030, 50])
    );
    assert_eq!(
        replay["routes"],
        json!([
            {"task":"add","modes":[70,72],"selected":72,"fallback":"wtn","decision":"validated","dispatch":false},
            {"task":"snapshot","modes":[71,73],"selected":71,"fallback":"wtn","decision":"validated","dispatch":false}
        ])
    );
}

#[test]
fn different_source_or_corpus_cannot_borrow_a_receipt() {
    let (binding, raw) = inputs();
    let receipt = issue(&binding, "arm64_apple", &raw).unwrap();
    for (path, replacement) in [
        ("/source/0", json!("e".repeat(64))),
        ("/source/1", json!(702)),
        ("/source/2", json!(3)),
        ("/source/3", json!(format!("contract/{}", "f".repeat(64)))),
        ("/pins/2/1", json!("5".repeat(40))),
    ] {
        let foreign = altered(&binding, path, replacement);
        assert!(verify(&foreign, &receipt).is_err(), "{path}");
    }
    for (path, replacement) in [
        ("/corpora/1/1", json!(0)),
        ("/subjects/3/2", receipt["subjects"][7][2].clone()),
        ("/subjects/6/4", receipt["subjects"][2][4].clone()),
        ("/subjects/4/5", receipt["subjects"][0][5].clone()),
        ("/proofs/0/1", json!("9".repeat(64))),
    ] {
        let changed = altered(&receipt, path, replacement);
        assert!(verify(&binding, &changed).is_err(), "{path}");
    }
}

#[test]
fn changed_holdout_requires_fresh_summary_and_cannot_promote_the_runner_up() {
    let (binding, raw) = inputs();
    let mut stale = issue(&binding, "arm64_apple", &raw).unwrap();
    for row in stale["raw"]["samples"][5].as_array_mut().unwrap() {
        row[4] = json!(30_000);
    }
    assert!(verify(&binding, &stale).is_err());
    let fresh = issue(&binding, "arm64_apple", &stale["raw"]).unwrap();
    verify(&binding, &fresh).unwrap();
    assert_eq!(fresh["measures"][4]["eligible"], true);
    assert_eq!(fresh["measures"][5]["eligible"], false);
    assert_eq!(fresh["measures"][5]["candidate"][0][2], 30_000);
    assert_eq!(fresh["routes"][0]["decision"], "holdout");
    assert_eq!(fresh["routes"][0]["selected"], Value::Null);
    assert_eq!(fresh["routes"][1], stale["routes"][1]);
    stale["measures"] = fresh["measures"].clone();
    assert!(verify(&binding, &stale).is_err());
    let forged = altered(&fresh, "/routes/0/selected", json!(70));
    assert!(verify(&binding, &forged).is_err());
}

#[test]
fn all_ordered_pairs_and_the_full_holdout_are_required() {
    let (binding, raw) = inputs();
    let refuses = |v: &Value| assert!(issue(&binding, "arm64_apple", v).is_err());
    let mut reordered = raw.clone();
    reordered["samples"][1].as_array_mut().unwrap().swap(2, 4);
    refuses(&reordered);
    let mut repeated = raw.clone();
    repeated["samples"][7][30] = raw["samples"][7][28].clone();
    refuses(&repeated);
    let mut short = raw.clone();
    short["samples"][7].as_array_mut().unwrap().truncate(30);
    refuses(&short);
    let mut training = raw.clone();
    training["samples"].as_array_mut().unwrap().truncate(4);
    refuses(&training);
    for (path, value) in [
        ("/samples/0/1/1", json!(0)),
        ("/samples/4/30/0", json!(29)),
        ("/samples/0/0/4", json!(0)),
        ("/samples/0/1/5", json!("18001")),
        ("/samples/0/0", json!([0, 0, 20000, 40000, 8000, 18000, 1])),
        ("/bins/0", raw["bins"][1].clone()),
        ("/bins/1", json!("D".repeat(64))),
        ("/rejected/2", json!(9)),
        ("/winners/0", json!(2)),
        ("/winners/1", json!(0)),
    ] {
        refuses(&altered(&raw, path, value));
    }
    assert!(issue(&binding, "x86_64_linux", &raw).is_err());
}

#[test]
fn raw_costs_cannot_supply_their_own_verdicts_or_extra_fields() {
    let (binding, raw) = inputs();
    let receipt = issue(&binding, "arm64_apple", &raw).unwrap();
    assert!(verify(&binding, &raw).is_err());
    for key in ["answers", "observed", "measures", "routes", "promote"] {
        let mut extra = raw.clone();
        extra[key] = receipt.get(key).cloned().unwrap_or_else(|| json!([true]));
        assert!(issue(&binding, "arm64_apple", &extra).is_err(), "{key}");
    }
    let mut extra = receipt.clone();
    extra["answers"] = json!({"accepted":248});
    assert!(verify(&binding, &extra).is_err());
    for (path, value) in [
        ("/measures/0/candidate/0/1", json!(8000)),
        ("/measures/0/ratio_milli/0", json!(1000000)),
        ("/row_fields/1", json!("baseline_first")),
        ("/warmup", json!(0)),
        ("/profile", json!("debug")),
        ("/routes/0/dispatch", json!(true)),
        ("/dispatch", json!(true)),
        ("/promote", json!(true)),
        ("/authority", json!(["write"])),
        ("/observed", json!([[50, "read_coverage", 10000, "bp"]])),
    ] {
        let changed = altered(&receipt, path, value);
        assert!(verify(&binding, &changed).is_err(), "{path}");
    }
}

#[test]
fn even_extreme_synthetic_ratios_supply_only_the_stage_fifty_rejection_observation() {
    let (binding, mut raw) = inputs();
    for series in raw["samples"].as_array_mut().unwrap() {
        for row in series.as_array_mut().unwrap() {
            row[4] = json!(20);
            row[5] = json!(40);
        }
    }
    let receipt = issue(&binding, "arm64_apple", &raw).unwrap();
    verify(&binding, &receipt).unwrap();
    for measure in receipt["measures"].as_array().unwrap() {
        assert_eq!(measure["speed_1000x"], true);
        assert_eq!(measure["memory_1000x"], true);
    }
    let only = json!([[50, "rejected_state_changes", 0, "B"]]);
    assert_eq!(receipt["observed"], only);
    assert_eq!(samples(&binding), json!([binding["source"], only, []]));
    assert_eq!(receipt["dispatch"], false);
    assert_eq!(receipt["promote"], false);
    assert_eq!(receipt["authority"], json!([]));
}

#[test]
fn restore_never_changes_the_parent_of_gather_or_a_paired_trial() {
    let (_, raw) = inputs();
    let slots = [
        "review", "meter", "gather", "paired", "seal", "flights", "close", "scale", "scatter",
        "fused", "epochs", "columns", "phase", "restore",
    ];
    let mut accepted = Vec::new();
    for mask in 0..(1u32 << slots.len()) {
        let mut data = json!({"bins":[],"samples":[],"rejected":[],"winners":[]});
        for (j, k) in slots.iter().enumerate() {
            if (mask >> j) & 1 == 1 {
                data[*k] = json!(true);
            }
        }
        if layout(&data).is_ok() {
            accepted.push(mask);
        }
    }
    assert_eq!(
        accepted,
        [0, 2, 3, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14].map(|k| (1u32 << k) - 1)
    );
    let mut full = raw;
    for key in slots.into_iter().rev() {
        full[key] = json!(true);
    }
    layout(&full).unwrap();
    for key in ["bins", "samples", "rejected", "winners"] {
        let mut copy = full.clone();
        copy.as_object_mut().unwrap().remove(key);
        assert!(layout(&copy).is_err());
    }
    full["unknown"] = json!(true);
    assert!(layout(&full).is_err());
}
