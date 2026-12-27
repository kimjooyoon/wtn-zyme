use serde_json::Value;

fn ticket(value: &Value) -> bool {
    let Some([version, action, digest, count]) = value.as_array().map(Vec::as_slice) else {
        return false;
    };
    version.as_u64() == Some(1)
        && action == "buy"
        && count.as_u64() == Some(3)
        && digest.as_str().is_some_and(|s| {
            s.len() == 64
                && s.bytes()
                    .all(|b| b.is_ascii_digit() || matches!(b, b'a'..=b'f'))
        })
}

pub(super) fn align(full: &[Value], sparse: &[Value], sent: &[usize]) -> crate::Result<Vec<Value>> {
    if full.is_empty() || sent.len() != sparse.len() || sent.len() > full.len() {
        return Err("align_count".into());
    }
    let mut retained = sent.iter().copied().zip(sparse);
    let mut aligned = Vec::with_capacity(full.len());
    for (ordinal, expected) in full.iter().enumerate() {
        if expected.is_null() {
            aligned.push(Value::Null);
            continue;
        }
        let (index, actual) = retained.next().ok_or("align_missing")?;
        if index != ordinal {
            return Err("align_index".into());
        }
        if !ticket(expected) || actual != expected {
            return Err("align_ticket".into());
        }
        aligned.push(actual.clone());
    }
    if retained.next().is_some() {
        return Err("align_extra".into());
    }
    Ok(aligned)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn buy(digit: &str) -> Value {
        json!([1, "buy", digit.repeat(64), 3])
    }

    #[test]
    fn leading_interior_and_trailing_holes() {
        let full = [
            Value::Null,
            buy("0"),
            Value::Null,
            Value::Null,
            buy("f"),
            Value::Null,
        ];
        let sparse = [buy("0"), buy("f")];
        assert_eq!(align(&full, &sparse, &[1, 4]).unwrap(), full);
        for sent in [
            [0, 4],
            [1, 3],
            [1, 5],
            [1, 6],
            [1, usize::MAX],
            [1, 1],
            [4, 1],
        ] {
            assert!(align(&full, &sparse, &sent).is_err());
        }
    }

    #[test]
    fn forged_reordered_and_repeated_tickets() {
        let full = [buy("a"), Value::Null, buy("b")];
        for sparse in [
            [buy("c"), buy("b")],
            [buy("b"), buy("a")],
            [buy("a"), buy("a")],
            [buy("a"), Value::Null],
        ] {
            assert!(align(&full, &sparse, &[0, 2]).is_err());
        }
        assert!(align(&full, &[buy("b"), buy("a")], &[2, 0]).is_err());
        assert!(align(&full, &[buy("a"), Value::Null, buy("b")], &[0, 1, 2]).is_err());
    }

    #[test]
    fn matching_malformed_values_are_never_tickets() {
        for invalid in [
            json!(false),
            json!({"id":1}),
            json!([1, "buy", "a".repeat(64)]),
            json!([1, "buy", "a".repeat(64), 3, null]),
            json!([1.0, "buy", "a".repeat(64), 3]),
            json!([2, "buy", "a".repeat(64), 3]),
            json!([1, "sell", "a".repeat(64), 3]),
            json!([1, "buy", "a".repeat(64), 3.0]),
            json!([1, "buy", "a".repeat(64), 2]),
            json!([1, "buy", "a".repeat(63), 3]),
            json!([1, "buy", "a".repeat(65), 3]),
            json!([1, "buy", null, 3]),
            buy("A"),
            buy("g"),
        ] {
            let rows = [invalid];
            assert!(align(&rows, &rows, &[0]).is_err());
        }
    }

    #[test]
    fn underflow_and_extra_records() {
        let full = [buy("a"), buy("b"), Value::Null];
        assert!(align(&full, &full[..1], &[0, 1]).is_err());
        assert!(align(&full, &full[..2], &[0]).is_err());
        assert!(align(&full, &full[..1], &[0]).is_err());
        assert!(align(&full, &[], &[]).is_err());
        assert!(align(&full, &full, &[0, 1, 2]).is_err());
        assert!(align(&full[..2], &full, &[0, 1, 2]).is_err());
    }

    #[test]
    fn empty_oracle_is_distinct_from_all_absent() {
        assert!(align(&[], &[], &[]).is_err());
        let holes = [Value::Null, Value::Null];
        assert_eq!(align(&holes, &[], &[]).unwrap(), holes);
        assert!(align(&holes, &[Value::Null], &[1]).is_err());
        assert!(align(&holes, &[buy("1")], &[0]).is_err());
    }

    #[test]
    fn all_retained_keep_their_original_positions() {
        let full = [buy("0"), buy("9"), buy("f")];
        assert_eq!(align(&full, &full, &[0, 1, 2]).unwrap(), full);
        let same = [buy("2"), buy("2")];
        assert_eq!(align(&same, &same, &[0, 1]).unwrap(), same);
        assert!(align(&same, &same, &[0, 0]).is_err());
    }
}
