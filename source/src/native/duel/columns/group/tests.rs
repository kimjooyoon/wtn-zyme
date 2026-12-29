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
        assert_eq!(compile::verified(&row, &input, [p, r])?, [code, reply]);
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

#[test]
fn pinned_selection_checks_revision_family_route_tails_and_both_encodings() -> Result<()> {
    let mut input = vec![];
    for name in ["reader_reset", "use_match"] {
        let x = json!([name, [[1, 2, 1, 1], [1, 2, 1, 2]]]);
        serde_json::to_writer(&mut input, &(71, [&x, &x]))?;
        input.push(10);
    }
    let rows = compile::build(&input, 2, false)?;
    let expect = rows[1].split(|&c| c == 10).nth(1).ok_or("oracle")?;
    let oracle: Value = serde_json::from_slice(expect)?;
    let mut pins = std::collections::BTreeSet::new();
    for joined in [false, true] {
        let [bytes, reply] = compile::build(&input, 2, joined)?;
        let op = if joined { 118 } else { 0 };
        let spec = json!([
            "preview_group",
            "test",
            op,
            [2, input.len(), bytes.len(), reply.len()],
            [hash(&input), hash(&bytes), hash(&reply)],
            "preview_group/test"
        ]);
        let pin = session::stamp(["g", "d", "p"], &spec)?;
        assert!(pins.insert(pin.clone()));
        for change in [["h", "d", "p"], ["g", "b", "p"], ["g", "d", "q"]] {
            assert_ne!(pin, session::stamp(change, &spec)?);
        }
        let mut other = spec.clone();
        other[1] = "other".into();
        let old = session::stamp(["g", "d", "p"], &other)?;
        let mut req = Vec::new();
        for q in [
            json!([76, pin, 1, 0, 1, 4096]),
            json!([76, old, 1, 0, 1, 4096]),
            json!([75, pin, 1, 0, 1, 4096]),
            json!([76, pin, 2, 0, 1, 4096]),
            json!([76, pin, 1, 2, 1, 4096]),
            json!([76, pin, 1, 0, 0, 4096]),
            json!([76, pin, 1, 0, 1, 63]),
            json!([76, pin, 1, 0, 1, 4096, null]),
            json!([76, pin, 1, 1, 2, 4096]),
        ] {
            serde_json::to_writer(&mut req, &q)?;
            req.push(10);
        }
        let mut out = vec![];
        session::serve(&pin, &spec, &reply, &req[..], &mut out)?;
        let data = serde_json::Deserializer::from_slice(&out)
            .into_iter::<Value>()
            .collect::<std::result::Result<Vec<_>, _>>()?;
        assert_eq!(data[0], json!([76, pin, op, 2, reply.len(), 4096, false]));
        assert_eq!(data[1], json!([76, 1, 0, 2, 1, 1, [oracle[2][0]], false]));
        for (v, i) in data[2..9].iter().zip([1, 1, 2, 3, 4, 5, 0]) {
            assert_eq!(*v, json!([-1, 27, i]));
        }
        assert_eq!(data[9], json!([76, 1, 1, 2, 1, 2, [oracle[2][1]], false]));
        for tail in [&b"[]"[..], &[b'0'; 161][..]] {
            let mut sink = vec![];
            assert!(session::serve(&pin, &spec, &reply, tail, &mut sink).is_err());
            assert_eq!(sink.iter().filter(|&&b| b == 10).count(), 1);
        }
        other[3][0] = 3.into();
        let mut empty = vec![];
        assert!(session::serve(&pin, &other, &reply, &b""[..], &mut empty).is_err());
        assert!(empty.is_empty());
    }
    Ok(())
}

#[test]
fn no_session_from_an_absent_unmatched_or_ambiguous_observation() -> Result<()> {
    let mut route = json!(["preview_group", "t", 118, [10, 512, 180, 123], [], "a"]);
    let record = json!(["preview_rows", "t", 10, [112, 123], 1, 0, [], "b", "a"]);
    let one = std::slice::from_ref(&record);
    assert!(session::evidence(&[], &route).is_err());
    assert!(session::evidence(&[record.clone(), record.clone()], &route).is_err());
    session::evidence(one, &route)?;
    for field in ["/1", "/2", "/3/0", "/3/3", "/5"] {
        let mut bad = route.clone();
        *bad.pointer_mut(field).unwrap() = json!(0);
        assert!(session::evidence(one, &bad).is_err());
    }
    route[2] = 0.into();
    route[3][3] = 112.into();
    session::evidence(one, &route)
}
