use super::*;

#[test]
fn same_image_cannot_hide_object_drift_or_a_missing_run() -> Result<()> {
    for mode in ["floor", "pair", "order"] {
        for digest in ["d", "e"] {
            let mut rs = [record(1), record(2)];
            assert!(current(&rs).is_err());
            for (i, r) in rs.iter_mut().enumerate() {
                super::super::tests::with_parts(&mut r.build);
                super::super::tests::with_object(
                    &mut r.build,
                    &r.origin[0],
                    if i == 0 { "d" } else { digest },
                );
            }
            current(&rs)?;
            assert_ne!(rs[0].build[4][3], rs[1].build[4][3]);
            let out = report(rs, &"b".repeat(64), &json!("arm64_linux"), mode)?;
            assert_eq!(out["compiler_object_match"], digest == "d");
            assert_eq!(out["candidate"].is_string(), digest == "d");
            if digest == "e" {
                assert_eq!(
                    page(out, None)?["hold"],
                    json!(["build", ["compiler_object"]])
                );
            }
        }
    }
    Ok(())
}
#[test]
fn section_deltas_only_explain_a_hold() -> Result<()> {
    for mode in ["floor", "order", "pair"] {
        let compare = |other: Record| {
            let mut first = record(1);
            super::super::tests::with_parts(&mut first.build);
            report([first, other], &"a".repeat(64), &json!("arm64_linux"), mode)
        };
        let missing = compare(record(2))?;
        assert!(missing["candidate"].is_null());
        assert_eq!(missing["image_parts"], json!(["missing"]));
        for (index, expected) in [(0, "text"), (1, "rodata"), (6, "build_id"), (9, "outside")] {
            for same_image in [true, false] {
                let mut other = record(2);
                super::super::tests::with_parts(&mut other.build);
                other.build[3][4][index][1] = json!("d".repeat(64));
                if !same_image {
                    other.build[0] = json!("f".repeat(64));
                }
                let out = compare(other)?;
                let reason = if same_image {
                    "image_parts"
                } else {
                    "executable"
                };
                assert!(out["candidate"].is_null());
                assert_eq!(out["image_parts"], json!([expected]));
                assert_eq!(out["drift"], json!([reason]));
                assert_eq!(page(out, None)?["hold"], json!(["build", [reason]]));
            }
        }
        let mut equal = record(2);
        super::super::tests::with_parts(&mut equal.build);
        let out = compare(equal)?;
        assert!(out["candidate"].is_string());
        assert_eq!(out["image_parts"], json!([]));
        assert_eq!(out["promote"], false);
    }
    Ok(())
}

#[test]
fn checkpoint_decisions_require_all_rules_and_have_no_authority() -> Result<()> {
    let choose = |b| {
        report(
            [record(1), b],
            &"e".repeat(64),
            &json!("arm64_linux"),
            "floor",
        )
    };
    let v = choose(record(2))?;
    assert_eq!(v["candidate"], "checkpoint::folded");
    assert_eq!(v["arms"], json!(["wtn", "lowered", "folded"]));
    assert_eq!(v["authority"], json!([]));
    let p = page(v.clone(), None)?;
    assert_eq!(p["next"][2], "floor");
    assert_eq!(p["dispatch"], false);
    assert_eq!(page(v.clone(), p["next"][3].as_str())?, v);
    for index in 0..checkpoint::NAMES.len() {
        for arm in 0..checkpoint::WIDTH {
            let mut bad = record(2);
            bad.floor[index].series[arm][PAIRS - 1] = u64::MAX;
            let held = choose(bad)?;
            assert!(held["candidate"].is_null());
            assert_eq!(held["rows"][index][4], false);
            assert_eq!(page(held, None)?["hold"][0], checkpoint::NAMES[index]);
        }
        let mut worse = record(2);
        worse.floor[index].first[2] = 2001;
        assert!(choose(worse)?["candidate"].is_null());
    }
    Ok(())
}

#[test]
fn high_action_bits_cannot_alias_a_valid_action() {
    for rev in [1, 2, u64::MAX] {
        for op in [3, 1 << 32, (1 << 32) + 1, (1 << 32) + 2, u64::MAX] {
            assert_eq!(original([op, 1, 2, rev, 1, 2, rev]), 0);
        }
    }
}

#[test]
fn only_the_matching_official_report_can_expand_a_small_decision() -> Result<()> {
    for mut out in [read(|_| {}), read(|r| r.prove = u64::MAX)] {
        let first = page(out.clone(), None)?;
        assert_eq!(first["candidate"], out["candidate"]);
        assert_eq!(first["hold"].is_null(), out["candidate"].is_string());
        let id = first["next"][3].as_str().unwrap();
        assert!(crate::record::digest(&json!(id)));
        assert!(first.to_string().len() < 256);
        assert_eq!(page(out.clone(), Some(id))?, out);
        out["rows"][1][1][1][1] = json!(99);
        assert!(page(out, Some(id)).is_err());
    }
    let mut out = read(|_| {});
    out["candidate"] = Value::Null;
    out["rows"][2][3] = json!([["duplicate_series", "projector"]]);
    let p = page(out, None)?;
    assert_eq!(
        p["hold"],
        json!(["boundary", ["duplicate_series", "projector"]])
    );
    for args in [
        vec![String::new()],
        vec!["a".repeat(63)],
        vec!["A".repeat(64)],
        vec!["a".repeat(64), "b".repeat(64)],
    ] {
        for mode in ["pair", "order", "floor"] {
            let mut call = vec!["11".to_owned(), mode.to_owned()];
            call.extend_from_slice(&args);
            assert_eq!(
                crate::advance::entry(&call).unwrap_err().to_string(),
                "review_pin"
            );
        }
    }
    Ok(())
}

#[test]
fn receipt_and_origin_must_cover_the_same_timings() -> Result<()> {
    let mut proof = crate::advance::tests::proof(0, 0);
    let row = super::super::tests::fixture(&proof.source);
    let raw = serde_json::to_vec(&row)?;
    let mut files = Bytes::from([(archive::AWARD.to_owned(), raw.clone())]);
    assert!(collect(&proof, &files).is_err());
    proof.controls["award"] = inspect(&raw, &proof.source)?;
    let v = collect(&proof, &files)?;
    assert_eq!(v.cases[0].series[3], [1; PAIRS]);
    assert_eq!(v.origin[1], proof.artifact);
    let attempt = proof.source[2].take();
    assert!(collect(&proof, &files).is_err());
    proof.source[2] = attempt;
    files.get_mut(archive::AWARD).unwrap().push(b' ');
    assert!(collect(&proof, &files).is_err());
    assert!(collect(&proof, &Bytes::new()).is_err());
    Ok(())
}

fn record(run: u64) -> Record {
    Record {
        build: super::super::tests::profile(),
        image: IMAGE_LIMIT,
        origin: json!([
            ["a".repeat(40), run, 1],
            [run, format!("sha256:{}", "b".repeat(64)), "z5-z0-1"],
            "c".repeat(64)
        ]),
        order: Case {
            series: [1_025_000, 2_000_000, 1000].map(|n| [n + run; PAIRS]),
            first: [3000, 4000, 2000],
            prove: 0,
        },
        floor: std::array::from_fn(|_| Case {
            series: [1_025_000, 5000, 1000].map(|n| [n + run; PAIRS]),
            first: [3000, 2000, 1000],
            prove: 0,
        }),
        cases: std::array::from_fn(|_| Case {
            series: [1_025_000, 2_000_000, 1_500_000, 1000].map(|n| [n + run; PAIRS]),
            first: [3000, 4000, 5000, 2000],
            prove: 1000,
        }),
    }
}

#[test]
fn perfect_clocks_cannot_qualify_across_builds() -> Result<()> {
    let mut shorter = record(2);
    shorter.image -= 1;
    let v = report(
        [record(1), shorter],
        &"a".repeat(64),
        &json!("arm64_linux"),
        "pair",
    )?;
    assert_eq!(v["drift"], json!(["image_B"]));
    assert!(v["candidate"].is_null());
    assert_eq!(v["image_B"], json!([IMAGE_LIMIT, IMAGE_LIMIT - 1]));
    for (ptr, field) in [
        ("/0", "executable"),
        ("/1", "recipe"),
        ("/2/0", "cpu"),
        ("/2/1", "rustc"),
        ("/2/2", "cfg"),
        ("/2/3", "cargo"),
        ("/2/4", "cc"),
        ("/2/5", "kernel"),
    ] {
        let mut other = record(2);
        *other.build.pointer_mut(ptr).unwrap() = json!("d".repeat(64));
        let out = report(
            [record(1), other],
            &"a".repeat(64),
            &json!("arm64_linux"),
            "pair",
        )?;
        assert_eq!(out["drift"], json!([field]));
        assert!(out["candidate"].is_null());
        for row in out["rows"].as_array().unwrap() {
            assert_eq!(row[3], json!([["build"]]));
            assert_eq!(row[4], false);
        }
        let brief = page(out, None)?;
        assert_eq!(brief["hold"], json!(["build", [field]]));
        assert_eq!(brief["retry"], false);
    }
    Ok(())
}

fn read(change: impl FnOnce(&mut Case)) -> Value {
    let mut other = record(2);
    change(&mut other.cases[3]);
    report(
        [record(1), other],
        &"a".repeat(64),
        &json!("arm64_linux"),
        "pair",
    )
    .unwrap()
}

#[test]
fn candidate_requires_every_case_and_does_not_grant_authority() {
    let v = read(|_| {});
    assert_eq!(v["candidate"], "Plan::projector");
    for row in v["rows"].as_array().unwrap() {
        assert_eq!(row[3], json!([]));
        assert_eq!(row[4], true);
    }
    assert!(v["memory_1000x"].is_null());
    assert_eq!(v["authority"], json!([]));
    for k in ["retry", "promote", "dispatch"] {
        assert_eq!(v[k], false);
    }
    let v = read(|r| r.series[3][29] = 1026);
    assert_eq!(v["candidate"], "Plan::projector");
    assert_eq!(v["rows"][3][4], false);
    for (i, arm) in ARMS.iter().enumerate() {
        let v = read(|r| r.series[i] = record(1).cases[3].series[i]);
        assert!(v["candidate"].is_null());
        assert_eq!(v["rows"][3][3][0], json!(["duplicate_series", arm]));
        for j in 0..PAIRS {
            for n in [1, u64::MAX] {
                let v = read(|r| r.series[i][j] = n);
                assert!(v["candidate"].is_null());
                assert_eq!(v["rows"][3][3][0], json!(["spread", arm]));
                assert_eq!(v["rows"][3][4], false);
            }
        }
    }
}

#[test]
fn strict_margin_and_proof_cost_are_both_required() {
    let mut a = record(1);
    let mut b = record(2);
    let left = &mut a.cases[0];
    let right = &mut b.cases[0];
    left.series[2] = [10000; PAIRS];
    right.series[2] = [10300; PAIRS];
    left.series[3] = [9698; PAIRS];
    right.series[3] = [9700; PAIRS];
    let score = |x: &Case, y: &Case| verdict("mixed", [x, y], true);
    assert_eq!(score(left, right)[3], json!([["gain"]]));
    right.series[3] = [9699; PAIRS];
    assert_eq!(score(left, right)[3], json!([]));
    right.series[2][0] = 10301;
    assert_eq!(score(left, right)[3], json!([["spread", "batch"]]));
    for v in [
        read(|r| r.prove = 1001),
        read(|r| r.first[3] = u64::MAX),
        read(|r| r.first[2] = 2999),
    ] {
        assert!(v["candidate"].is_null());
        assert_eq!(v["rows"][3][3], json!([["first"]]));
    }
}

#[test]
fn a_bad_clock_cannot_become_a_cost_bound() {
    let row = json!({"samples_ns":vec![[1; PAIRS]; 3],"first_ns":[1,1,1],"projector":{"samples_ns":vec![1; PAIRS],"first_ns":1,"prove_ns":1}});
    assert!(Case::parse(&row).is_ok());
    for pointer in [
        "/samples_ns/0/0",
        "/first_ns/1",
        "/projector/samples_ns/30",
        "/projector/first_ns",
        "/projector/prove_ns",
    ] {
        for bad in [json!(0), json!(null), json!(false), json!(-1), json!("0")] {
            let mut mutated = row.clone();
            *mutated.pointer_mut(pointer).unwrap() = bad;
            assert!(Case::parse(&mutated).is_err());
        }
    }
}

#[test]
fn order_bound_to_own_series_and_canonical_report() -> Result<()> {
    let choose = |b| {
        report(
            [record(1), b],
            &"f".repeat(64),
            &json!("arm64_linux"),
            "order",
        )
    };
    let good = choose(record(2))?;
    assert_eq!(good["candidate"], "Discovery::order_indexed");
    assert_eq!(good["arms"], json!(["wtn", "zyme", "indexed"]));
    assert_eq!(good["rows"][0][4], true);
    let p = page(good.clone(), None)?;
    assert_eq!(p["next"][2], "order");
    assert_eq!(p["scope"], "synthetic_order");
    assert_eq!(p["authority"], json!([]));
    for field in ["promote", "retry", "dispatch"] {
        assert_eq!(p[field], false);
    }
    let digest = p["next"][3].as_str().unwrap();
    assert_eq!(page(good.clone(), Some(digest))?, good);
    assert!(page(read(|_| {}), Some(digest)).is_err());
    for i in 0..3 {
        for item in 0..PAIRS {
            let mut b = record(2);
            b.order.series[i][item] = u64::MAX;
            let held = choose(b)?;
            assert!(held["candidate"].is_null());
            assert_eq!(page(held, None)?["hold"][1][0], "spread");
        }
        let mut b = record(2);
        b.order.series[i] = record(1).order.series[i];
        assert_eq!(page(choose(b)?, None)?["hold"][1][0], "duplicate_series");
    }
    let mut b = record(2);
    b.order.first[2] = 3001;
    assert_eq!(page(choose(b)?, None)?["hold"][1], json!(["first"]));
    let mut b = record(2);
    b.build[1] = json!("c".repeat(64));
    assert_eq!(
        page(choose(b)?, None)?["hold"],
        json!(["build", ["recipe"]])
    );
    Ok(())
}

#[test]
fn ordered_cost_cannot_borrow_another_receipt() -> Result<()> {
    let mut proof = crate::advance::tests::proof(0, 0);
    let raw = serde_json::to_vec(&super::super::tests::fixture(&proof.source))?;
    proof.controls["award"] = inspect(&raw, &proof.source)?;
    let files = Bytes::from([(archive::AWARD.to_owned(), raw)]);
    let v = collect(&proof, &files)?;
    assert_eq!(v.order.series[2], [6; PAIRS]);
    assert_eq!(v.floor[0].series[0], [11; PAIRS]);
    assert_eq!(v.floor[2].series[0], [13; PAIRS]);
    let saved = proof.controls["award"]["checkpoint"].clone();
    proof.controls["award"]["checkpoint"]["cases"][0]["ns"][0][1] = json!(1);
    assert!(collect(&proof, &files).is_err());
    proof.controls["award"]["checkpoint"] = saved;
    proof.controls["award"]["discovery"]["order"]["ns"][2][1] = json!(1);
    assert!(collect(&proof, &files).is_err());
    Ok(())
}
