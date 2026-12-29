use super::{
    R, Value, array, hash, json,
    phases::{num, pin},
    references::LIFE,
};

pub(super) const STAGES: [(&str, u64); 13] = [
    ("audit", 2),
    ("frames", 4),
    ("compiler", 5),
    ("feedback", 2),
    ("matrix", 2),
    ("protocol", 2),
    ("route", 3),
    ("cost", 4),
    ("graph", 20),
    ("checkpoint", 4),
    ("fixtures", 3),
    ("trial", 2),
    ("suite", 5),
];

pub(super) fn expand(w: &mut Value) -> R<()> {
    for job in ["z0", "l0"] {
        let steps = w["jobs"][job]["steps"].as_array_mut().ok_or((35, 0))?;
        let at = steps
            .iter()
            .position(|s| s["run"] == "sh ci/queue.sh")
            .ok_or((35, 0))?;
        let test = &mut steps[at];
        let extra = STAGES.map(|(stage, minutes)| {
            let mut step = test.clone();
            step["name"] = json!(format!("queue.{stage}"));
            step["run"] = json!(format!("sh ci/queue.sh {stage}"));
            step["timeout-minutes"] = json!(minutes);
            if stage == "cost" {
                step["if"] = json!("github.ref == 'refs/heads/native/check'");
            }
            if stage == "graph" {
                step["env"]["RUST_TEST_THREADS"] = json!("2");
            }
            step
        });
        test["env"]["ZYME_QUEUE_STAGE"] = json!("prepare");
        steps.splice(at + 1..at + 1, extra);
    }
    Ok(())
}

pub(super) fn wire(w: &mut Value) -> R<()> {
    let depth = super::span::MAX + 1;
    let host = &mut w["jobs"]["host"];
    host["steps"][0]["with"]["fetch-depth"] = json!(depth);
    host["steps"][1]["env"]["ZYME_BEFORE"] = json!("${{ github.event.before }}");
    host["outputs"]["original"] = json!("${{ steps.route.outputs.original }}");
    for job in ["z0", "l0"] {
        let limit = w["jobs"][job]["timeout-minutes"].as_u64().ok_or((35, 0))?;
        let step = w["jobs"][job]["steps"]
            .as_array_mut()
            .ok_or((35, 0))?
            .iter_mut()
            .find(|s| s["name"] == "test" && s["run"] == "sh ci/queue.sh")
            .ok_or((35, 0))?;
        if limit > 5 {
            step["timeout-minutes"] = json!(limit - 5);
        }
        step["env"]["ZYME_BEFORE"] = json!("${{ github.event.before }}");
        step["env"]["ZYME_DEPTH"] = json!(depth.to_string());
        step["env"]["ZYME_ORIGINAL"] = json!("${{ needs.host.outputs.original }}");
    }
    Ok(())
}

fn pair(v: &Value) -> R<()> {
    let [a, b] = array(v, 3)? else {
        return Err((27, 3));
    };
    if a == b || !pin(a, 64) || !pin(b, 64) {
        return Err((27, 3));
    }
    Ok(())
}

pub(crate) fn select(scope: &Value, seen: &Value) -> R<Value> {
    let [revision, lock, tools, recipe, cpu] = array(scope, 2)? else {
        return Err((27, 2));
    };
    if !pin(revision, 40)
        || [lock, tools, recipe].iter().any(|v| !pin(v, 64))
        || !matches!(cpu.as_str(), Some("arm64_linux" | "arm64_apple"))
    {
        return Err((27, 2));
    }
    let key = hash(&json!([55, 7, 1, LIFE, scope]));
    let [grant, clock, bytes] = array(seen, 3)? else {
        return Err((27, 3));
    };
    let now = num(clock)?;
    if now == 0 {
        return Err((27, 3));
    }
    if !bytes.is_null() {
        pair(bytes)?
    }
    let reason = if grant.is_null() {
        1
    } else {
        let [run, id, artifact, previous, stamp, expected] = array(grant, 3)? else {
            return Err((27, 3));
        };
        let [sha, origin, attempt] = array(run, 3)? else {
            return Err((27, 3));
        };
        let used = num(stamp)?;
        if !pin(sha, 40)
            || !pin(artifact, 64)
            || !pin(previous, 64)
            || used == 0
            || num(id)? == 0
            || num(origin)? == 0
            || num(attempt)? == 0
        {
            return Err((27, 3));
        }
        pair(expected)?;
        if previous != &key {
            2
        } else if used > now {
            3
        } else if now - used >= LIFE {
            4
        } else if bytes.is_null() {
            5
        } else if bytes != expected {
            6
        } else {
            0
        }
    };
    Ok(json!([55, 7, key, reason, false]))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn neither_file_can_substitute_for_the_other_and_renewal_is_external() {
        let scope = json!([
            "0".repeat(40),
            "a".repeat(64),
            "b".repeat(64),
            "c".repeat(64),
            "arm64_linux"
        ]);
        let pair = json!(["d".repeat(64), "e".repeat(64)]);
        let cold = select(&scope, &json!([null, 100, pair])).unwrap();
        assert_eq!(cold[3], 1);
        let a = json!([
            ["f".repeat(40), 27, 2],
            39,
            "1".repeat(64),
            cold[2],
            100,
            pair
        ]);
        for (n, why) in [(99, 3), (100, 0), (3699, 0), (3700, 4), (3701, 4)] {
            assert_eq!(
                select(&scope, &json!([a, n, pair])).unwrap(),
                json!([55, 7, cold[2], why, false])
            );
        }
        for i in 0..5 {
            let mut other = scope.clone();
            other[i] = if i == 4 {
                json!("arm64_apple")
            } else {
                json!("3".repeat(if i == 0 { 40 } else { 64 }))
            };
            assert_eq!(select(&other, &json!([a, 100, pair])).unwrap()[3], 2);
        }
        for i in 0..2 {
            let mut bad = pair.clone();
            bad[i] = json!("3".repeat(64));
            assert_eq!(select(&scope, &json!([a, 100, bad])).unwrap()[3], 6);
        }
        assert_eq!(select(&scope, &json!([a, 100, null])).unwrap()[3], 5);
        for p in [
            "/0/0", "/0/1", "/0/2", "/1", "/2", "/3", "/4", "/5/0", "/5/1",
        ] {
            let mut bad = a.clone();
            *bad.pointer_mut(p).unwrap() = Value::Null;
            assert!(select(&scope, &json!([bad, 100, pair])).is_err());
        }
    }
}
