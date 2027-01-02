use super::*;
use wtn_zyme::blood_live::CAPTURES;

#[test]
fn runtime_witnesses_require_an_exact_source_and_declared_checks() {
    let keys: Vec<_> = CAPTURES.iter().map(|c| c.scope).collect();
    edits::unchanged(&keys).unwrap();
    for &item in CAPTURES {
        let text = fs::read_to_string(item.source).unwrap();
        let spec = load(item.spec).unwrap();
        let counts = names(item, &spec, &text).unwrap();
        let mut bad = spec.clone();
        let field = if pair::applies(item.scope) {
            let (frozen, generated, refused) = match item.scope {
                "choice" => (46, 32, 5),
                "approval" => (34, 29, 9),
                _ => unreachable!(),
            };
            assert_eq!(
                counts,
                json!({"static":frozen,"live":generated,"rejected":refused})
            );
            bad["kernel"]["reject"].as_array_mut().unwrap().pop();
            assert!(names(item, &bad, &text).is_err());
            "static"
        } else {
            assert_eq!(
                counts["live"],
                spec["kernel"]["live"]["theorems"].as_array().unwrap().len()
            );
            "theorems"
        };
        matches_source(item, &text).unwrap();
        assert!(matches_source(item, &format!("{text}\n")).is_err());
        assert!(names(item, &spec, &text.replacen("theorem ", "example ", 1)).is_err());
        assert!(names(item, &spec, &text.replacen("\x60\x60", "", 1)).is_err());
        let mut bad = spec.clone();
        bad["kernel"][field][item.units[0]] = json!([]);
        assert!(names(item, &bad, &text).is_err());
        if let Some(dep) = item.requires {
            let other = scope(dep).unwrap();
            assert!(matches_source(other, &text).is_err());
            assert!(
                text.lines()
                    .any(|line| line == format!("import {}", crate::name(other.source)))
            );
        }
    }
}

#[test]
fn catalog_and_same_job_product_evidence_are_distinct() {
    let rows: Vec<_> = wtn_zyme::blood_scopes()
        .map(|(group, roots, sha)| json!([group, 0, roots, 0, sha]))
        .collect();
    let mut report = json!({"v":1,"status":"verified","kernel":KERNEL,"engine":"blood-lean","rows":rows,
        "compiled":wtn_zyme::blood_sources().count(),"table":digest(Path::new("src/blood/table.rs")).unwrap()});
    let keys = ["rewardread", "targethistory"];
    portfolio(&report, &keys).unwrap();
    assert!(portfolio(&report, &["unbound"]).is_err());
    for field in [
        "status", "v", "compiled", "kernel", "table", "rows", "engine",
    ] {
        let mut stale = report.clone();
        stale[field] = Value::Null;
        assert!(portfolio(&stale, &keys).is_err());
    }
    for row in report["rows"].as_array_mut().unwrap() {
        if row[0] == "rewardread" {
            row[4] = json!("stale");
        }
    }
    assert!(portfolio(&report, &keys).is_err());
}

#[test]
fn witness_inputs_are_bounded_before_build() {
    for (key, n) in [
        ("rewardflow", 14),
        ("rewardresume", 14),
        ("targethistory", 47),
        ("targetascii", 58),
        ("rewardrevision", 4),
        ("choice", 8),
        ("approval", 1),
    ] {
        assert!(valid(key, &[n.to_string()]));
        assert!(!valid(key, &[(n + 1).to_string()]));
        assert!(!valid(key, &["-1".into()]));
        assert!(!valid(key, &["0".into(), "0".into()]));
    }
    assert!(valid("rewardread", &["511".into(), u64::MAX.to_string()]));
    assert!(!valid("rewardread", &["512".into(), "2".into()]));
    assert!(!valid(
        "rewardread",
        &["0".into(), "18446744073709551616".into()]
    ));
    assert!(!valid("rewardread", &["0".into()]));
    for item in CAPTURES {
        assert!(scope(item.script).is_err());
        assert!(scope(item.source).is_err());
        assert!(run(item.scope, &["emit".into(), ".".into()]).is_err());
    }
}
