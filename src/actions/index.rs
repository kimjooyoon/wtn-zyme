use super::{
    R, Value, array, hash, json,
    phases::{num, pin},
    references::LIFE,
};

pub(super) fn steps() -> [Value; 2] {
    let guard = "github.event_name == 'push' && github.repository == 'kimjooyoon/wtn-zyme' && (github.ref == 'refs/heads/main' || github.ref == 'refs/heads/native/check')";
    let prefix = "zyme-scip-v1-${{ runner.os }}-${{ runner.arch }}-${{ hashFiles('ci/source.json','ci/lookup.json','ci/lookup.sh','source/src/native/duel/columns/lookup/*.rs','src/actions/index.rs') }}-";
    [
        json!({"name":"index.slot","id":"index_slot","if":guard,
            "run":format!("echo slot=$(( $(date +%s) / {} )) >> \"$GITHUB_OUTPUT\"", LIFE/2)}),
        json!({"name":"index.restore","if":"steps.index_slot.outputs.slot != ''",
            "uses":super::ops()[1][3]["uses"],
            "with":{"path":"target/zyme-scip","key":format!("{prefix}${{{{ steps.index_slot.outputs.slot }}}}"),
                "restore-keys":prefix}}),
    ]
}

pub(crate) fn select(scope: &Value, entry: &Value) -> R<Value> {
    let [formal, wtn, input, tool, platform] = array(scope, 0)? else {
        return Err((27, 0));
    };
    if !pin(formal, 40)
        || !pin(wtn, 40)
        || !pin(input, 64)
        || !pin(tool, 64)
        || !matches!(platform.as_str(), Some("arm64_apple" | "arm64_linux"))
    {
        return Err((27, 0));
    }
    let key = hash(&json!([55, 6, 1, LIFE, scope]));
    let reason = if entry.is_null() {
        2
    } else {
        let [origin, used, now, expected, actual] = array(entry, 1)? else {
            return Err((27, 1));
        };
        if ![origin, expected, actual].iter().all(|v| pin(v, 64)) {
            return Err((27, 1));
        }
        let (used, now) = (num(used)?, num(now)?);
        if origin != &key {
            1
        } else if used == 0 || now < used {
            3
        } else if now - used >= LIFE {
            4
        } else if expected != actual {
            5
        } else {
            0
        }
    };
    Ok(json!([55, 6, key, reason, false]))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn index_reuse_is_bounded_by_all_inputs_and_never_skips_checks() {
        let scope = json!([
            "a".repeat(40),
            "b".repeat(40),
            "c".repeat(64),
            "d".repeat(64),
            "arm64_linux"
        ]);
        let absent = select(&scope, &Value::Null).unwrap();
        let key = &absent[2];
        assert_eq!(absent[3], 2);
        let mut v = json!([key, 100, 3699, "f".repeat(64), "f".repeat(64)]);
        for (i, other) in [
            "0".repeat(40),
            "1".repeat(40),
            "2".repeat(64),
            "3".repeat(64),
            "arm64_apple".to_string(),
        ]
        .into_iter()
        .enumerate()
        {
            let mut changed = scope.clone();
            changed[i] = json!(other);
            assert_eq!(select(&changed, &v).unwrap()[3], 1);
        }
        for (now, reason) in [(99, 3), (100, 0), (3699, 0), (3700, 4), (3701, 4)] {
            v[2] = json!(now);
            assert_eq!(
                select(&scope, &v).unwrap(),
                json!([55, 6, key, reason, false])
            );
        }
        v[2] = json!(100);
        v[4] = json!("0".repeat(64));
        assert_eq!(select(&scope, &v).unwrap()[3], 5);
        v[2] = json!(1u64 << 53);
        assert!(select(&scope, &v).is_err());
        assert!(select(&scope, &json!([])).is_err());
    }
}
