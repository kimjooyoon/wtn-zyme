use super::{Path, Result, Value, check, json};
use crate::{gate::read, record::record};

const LABELS: [&str; 3] = ["bridge.test", "bridge.meter", "wtn.reference"];
const TARGETS: [(&str, &str); 4] = [
    ("wtn_zyme", "lib"),
    ("wtn-zyme-bridge", "bin"),
    ("zyme-meter", "example"),
    ("zyme-heap", "example"),
];

fn artifacts(input: &[u8], binaries: [&Path; 3]) -> Result<[bool; 4]> {
    let mut seen = [None; 4];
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
        if i != 0 {
            let exe = row["executable"].as_str().ok_or("build_path")?;
            check(
                Path::new(exe).canonicalize()? == binaries[i - 1],
                "build_binary",
            )?;
        }
        seen[i] = Some(row["fresh"].as_bool().ok_or("build_fresh")?);
    }
    let [Some(lib), Some(bin), Some(meter), Some(heap)] = seen else {
        return Err("build_targets".into());
    };
    check(finished, "build_eof")?;
    Ok([lib, bin, meter, heap])
}

pub(in super::super) fn collect(base: Option<&str>, binaries: [&Path; 3]) -> Result<Value> {
    let Some(dir) = base else {
        return Ok(Value::Null);
    };
    let cache = artifacts(&read(&format!("{dir}/artifacts"), 4 << 20)?, binaries)?;
    let costs = read(&format!("{dir}/times"), 1024)?
        .split_inclusive(|b| *b == b'\n')
        .map(record)
        .collect::<Result<Vec<_>>>()?;
    Ok(json!([costs, cache]))
}

pub(in super::super) fn verify(data: &Value, run: u64) -> Result<Vec<Value>> {
    if data.is_null() && run == 0 {
        return Ok(vec![json!(["scale", "build", "unobserved"])]);
    }
    let [costs, cache]: [Value; 2] = serde_json::from_value(data.clone())?;
    let flags: Vec<bool> = serde_json::from_value(cache.clone())?;
    check(matches!(flags.len(), 3 | 4), "build_count")?;
    let rows: [[Value; 5]; 3] = serde_json::from_value(costs)?;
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
            artifacts(bytes.as_bytes(), [&path, &path, &path])
        };
        assert!(read(&lines).is_err());
        lines.push(json!({"reason":"build-finished","success":true}));
        assert_eq!(read(&lines)?, [true; 4]);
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
