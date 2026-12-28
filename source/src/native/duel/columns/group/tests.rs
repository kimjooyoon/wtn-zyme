use super::*;

#[test]
fn group_rejects_partial_uncertain_and_costlier_arms() -> Result<()> {
    let spec = json!(["test", [10, 800, 600, 200], null, [401, 211], 2]);
    let rows = (0..PAIRS as u64)
        .map(|i| [i, i % 2, 2000, 8192, 1000, 4096])
        .collect::<Vec<_>>();
    let samples = delta::encode(&rows)?;
    let heap = json!([[1000, 512], [800, 511]]);
    assert!(decide(&spec, &heap, &samples)?.0);
    for h in [
        json!([[1000, 512], [1001, 511]]),
        json!([[1000, 512], [800, 513]]),
    ] {
        assert!(!decide(&spec, &h, &samples)?.0);
    }
    let mut s = spec.clone();
    s[3][0] = json!(600);
    assert!(!decide(&s, &heap, &samples)?.0);
    let mut noisy = rows.clone();
    noisy[0][2] = 2100;
    assert!(!decide(&spec, &heap, &delta::encode(&noisy)?)?.0);
    for invalid in [json!(null), json!(rows), json!(&rows[..30])] {
        assert!(decide(&spec, &heap, &invalid).is_err());
    }
    Ok(())
}

#[test]
fn emit_needs_the_ordered_source_reply_and_both_caps_for_either_route() -> Result<()> {
    let a = [1, 2, 1, 1];
    let b = [1, 2, 1, 2];
    let mut input = vec![];
    for op in ["reader_reset", "use_match"] {
        let row = json!([op, [a, b]]);
        serde_json::to_writer(&mut input, &(71, [&row, &row]))?;
        input.push(10);
    }
    let [base, answer] = compile::build(&input, 2, false)?;
    let [frame, joined] = compile::build(&input, 2, true)?;
    assert_eq!(envelope(&answer)?, joined);
    assert!(compile::build(&input, 1, true).is_err());
    assert!(compile::build(&input, 3, true).is_err());
    assert!(compile::build(&input[..input.len() - 1], 2, true).is_err());
    let mut rotated = input.clone();
    rotated.rotate_left(input.iter().position(|v| *v == 10).unwrap() + 1);
    for (op, code, reply) in [(0, base, answer), (118, frame, joined)] {
        let (p, r) = (code.len(), reply.len());
        let row = json!([
            "preview_group",
            "test",
            op,
            [2, input.len(), p, r],
            [hash(&input), hash(&code), hash(&reply)]
        ]);
        assert_eq!(compile::verified(&row, &input, [p, r])?, code);
        assert!(compile::verified(&row, &rotated, [p, r]).is_err());
        assert!(compile::verified(&row, &input, [p - 1, r]).is_err());
        assert!(compile::verified(&row, &input, [p, r - 1]).is_err());
        for field in ["/2", "/3/0", "/3/1", "/3/2", "/3/3", "/4/0", "/4/1", "/4/2"] {
            let mut corrupt = row.clone();
            *corrupt.pointer_mut(field).unwrap() = json!(255);
            assert!(compile::verified(&corrupt, &input, [p, r]).is_err());
        }
    }
    Ok(())
}

#[test]
fn unmeasured_groups_cannot_supply_samples_or_a_made_up_route() -> Result<()> {
    let s = json!(["large", [18, 5000000, 1200000, 300000], null, null, 0]);
    assert!(!decide(&s, &Value::Null, &Value::Null)?.0);
    assert!(decide(&s, &Value::Null, &json!([])).is_err());
    assert!(decide(&s, &json!([1, 1]), &Value::Null).is_err());
    assert!(envelope(b"[70,1,[]]\n").is_err());
    let mut entries = vec![json!([s]), json!([1])];
    let a = seal(&entries)?;
    entries.reverse();
    assert_ne!(a, seal(&entries)?);
    Ok(())
}
