use super::super::columns::lookup;
use super::{Path, Result, Value, check, json};
use crate::{gate::read, record::record};

pub(in crate::native) const LABELS: [&str; 6] = [
    "bridge.test",
    "bridge.meter",
    "wtn.reference",
    "formal.build",
    "formal.index",
    "formal.reuse",
];
const TARGETS: [(&str, &str); 5] = [
    ("wtn_zyme", "lib"),
    ("wtn-zyme-bridge", "bin"),
    ("zyme-meter", "example"),
    ("zyme-heap", "example"),
    ("wtn-zyme-stage", "bin"),
];

fn artifacts(input: &[u8], binaries: [&Path; 4]) -> Result<[bool; 5]> {
    let mut seen = [None; 5];
    let mut finished = false;
    for line in input.split_inclusive(|b| *b == b'\n') {
        check(!finished, "build_trailing")?;
        let row = record(line)?;
        if row["reason"] == "build-finished" {
            finished = row["success"] == true;
            check(finished, "build_failed")?;
            continue;
        }
        if row["reason"] != "compiler-artifact" {
            continue;
        }
        let target = &row["target"];
        let Some(i) = TARGETS.iter().position(|(name, _)| target["name"] == *name) else {
            continue;
        };
        let profile = &row["profile"];
        check(
            seen[i].is_none()
                && target["kind"] == json!([TARGETS[i].1])
                && profile["test"] == false
                && profile["debug_assertions"] == false
                && profile["overflow_checks"] == true
                && profile["opt_level"] == "3",
            "build_profile",
        )?;
        if i == 1 {
            check(
                row["features"]
                    .as_array()
                    .is_some_and(|set| set.iter().any(|v| v == "sparse-phases")),
                "build_sparse_phases",
            )?;
        }
        if i != 0 {
            let exe = row["executable"].as_str().ok_or("build_path")?;
            check(
                Path::new(exe).canonicalize()? == binaries[i - 1],
                "build_binary",
            )?;
        }
        seen[i] = Some(row["fresh"].as_bool().ok_or("build_fresh")?);
    }
    let [Some(lib), Some(bin), Some(meter), Some(heap), Some(stage)] = seen else {
        return Err("build_targets".into());
    };
    check(finished, "build_eof")?;
    Ok([lib, bin, meter, heap, stage])
}

pub(in super::super) fn collect(base: Option<&str>, binaries: [&Path; 4]) -> Result<Value> {
    let Some(dir) = base else {
        return Ok(Value::Null);
    };
    let cache = artifacts(&read(&format!("{dir}/artifacts"), 4 << 20)?, binaries)?;
    let costs = read(&format!("{dir}/times"), 1024)?
        .split_inclusive(|b| *b == b'\n')
        .map(record)
        .collect::<Result<Vec<_>>>()?;
    let capture = record(&read(&format!("{dir}/lookup.json"), 8192)?)?;
    let [expected, index] = capture.as_array().ok_or("index_capture")?.as_slice() else {
        return Err("index_capture".into());
    };
    let reference = record(&read(&format!("{dir}/reference"), 8192)?)?;
    if costs.len() == 6 {
        let probe = record(&read(&format!("{dir}/reuse"), 8192)?)?;
        let [reply, repeat] = probe.as_array().ok_or("index_repeat")?.as_slice() else {
            return Err("index_repeat".into());
        };
        check(reply == expected, "index_equality")?;
        return Ok(json!([costs, cache, index, repeat, reference]));
    }
    check(
        !Path::new(dir).join("reuse").try_exists()?,
        "index_trailing",
    )?;
    Ok(json!([costs, cache, index, reference]))
}

pub(in super::super) fn verify(data: &Value, run: u64) -> Result<Vec<Value>> {
    if data.is_null() && run == 0 {
        return Ok(vec![json!(["scale", "build", "unobserved"])]);
    }
    let [costs, cache, extra @ ..] = data.as_array().ok_or("build_rows")?.as_slice() else {
        return Err("build_rows".into());
    };
    let extra = if super::super::original::present(data) {
        let (reference, rest) = extra.split_last().ok_or("original_missing")?;
        check(
            reference.as_array().is_some_and(|a| a.len() == 6) && !rest.is_empty(),
            "original_shape",
        )?;
        rest
    } else {
        extra
    };
    let flags: Vec<bool> = serde_json::from_value(cache.clone())?;
    check(
        matches!(flags.len(), 3 | 4) || flags.len() == 5 && super::super::original::present(data),
        "build_count",
    )?;
    let rows: Vec<[Value; 5]> = serde_json::from_value(costs.clone())?;
    check(
        matches!((extra.len(), rows.len()), (0, 3) | (1, 5) | (2, 6)),
        "build_scope",
    )?;
    let mut out = vec![json!([
        "scale",
        "fresh",
        &TARGETS.map(|t| t.0)[..flags.len()],
        cache,
        "overflow_checks",
        true
    ])];
    for (i, [index, label, code, ms, rss]) in rows.into_iter().enumerate() {
        check(
            index == i + 1
                && label == LABELS[i]
                && code == 0
                && ms.is_u64()
                && rss.as_u64().is_some_and(|n| n > 0),
            "build_observation",
        )?;
        out.push(json!(["scale", "build", label, "ms", ms, "peak_B", rss]));
    }
    if let [entry, more @ ..] = extra {
        let mut row = lookup::cache::verify(entry)?;
        let cold = row[2]["reused"] == false;
        check(cold != more.is_empty(), "index_required")?;
        if let [second] = more {
            check(
                lookup::cache::verify(second)?[2]["reused"] == true
                    && second[0] == entry[0]
                    && second[4] == entry[4]
                    && second[3]["bytes"] == entry[3]["bytes"],
                "index_reuse",
            )?;
            row[2]["repeat"] = json!({"source":"/ledger/raw/scale/0/3","queries":second[3]["answers"],"index_us":second[3]["index"],"reused":true});
        }
        out.push(row);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_checked_release_per_target() -> Result<()> {
        let path = std::env::current_exe()?.canonicalize()?;
        let mut lines = TARGETS.map(|(name,kind)| json!({
            "reason":"compiler-artifact","target":{"name":name,"kind":[kind]},
            "profile":{"test":false,"overflow_checks":true,"debug_assertions":false,"opt_level":"3"},
            "fresh":true,"executable":path
        })).to_vec();
        let read = |v: &[Value]| {
            let bytes = v.iter().map(|r| format!("{r}\n")).collect::<String>();
            artifacts(bytes.as_bytes(), [&path; 4])
        };
        assert!(read(&lines).is_err());
        lines.push(json!({"reason":"build-finished","success":true}));
        for features in [
            Value::Null,
            json!([]),
            json!(["sparse"]),
            json!("sparse-phases"),
        ] {
            lines[1]["features"] = features;
            assert!(read(&lines).is_err());
        }
        lines[1]["features"] = json!(["sparse-phases"]);
        assert_eq!(read(&lines)?, [true; 5]);
        for i in 0..TARGETS.len() {
            let mut missing = lines.clone();
            missing.remove(i);
            assert!(read(&missing).is_err());
            let mut dup = lines.clone();
            dup.insert(i, lines[i].clone());
            assert!(read(&dup).is_err());
            let mut weaker = lines.clone();
            weaker[i]["profile"]["overflow_checks"] = false.into();
            assert!(read(&weaker).is_err());
        }
        lines[1]["executable"] = json!(path.parent());
        assert!(read(&lines).is_err());
        Ok(())
    }

    #[test]
    fn no_unsigned_build_claim_for_ci() {
        assert!(verify(&Value::Null, 0).is_ok());
        assert!(verify(&Value::Null, 1).is_err());
        let mut r = json!([
            [
                [1, LABELS[0], 0, 0, 400],
                [2, LABELS[1], 0, 60, 700],
                [3, LABELS[2], 0, 920, 10]
            ],
            [false, true, false]
        ]);
        assert!(verify(&r, 1).is_ok());
        r[1] = json!([false, true, false, true]);
        assert!(verify(&r, 1).is_ok());
        r[1] = json!([false, true, false, true, true]);
        assert!(verify(&r, 1).is_err());
        r[1] = json!([false, true, false, true]);
        r[0][0][2] = 1.into();
        assert!(verify(&r, 1).is_err());
        r[0][0] = r[0][1].clone();
        assert!(verify(&r, 1).is_err());
    }
}
