use super::*;

#[test]
fn both_endpoints_and_every_query_bound_to_published_rows() -> Result<()> {
    let samples = (0..31)
        .map(|i| (i, i % 2, [[100, 10, 20], [70, 8, 21]]))
        .collect::<Vec<_>>();
    let mut rows = Vec::new();
    let roots = [66, 72].map(|rev| image::root(&fixture::answers(rev), rev).unwrap());
    let bank = Epochs::open(&json!(roots)).map_err(|_| "bank")?;
    for ((op, _), id) in Epochs::steps().zip(ids()) {
        let case = fixture::Case::make(op, id)?;
        let v: Value = serde_json::from_slice(&case.input)?;
        let output = bank
            .run(&v[2], &json!(65536))
            .map_err(|e| format!("{op}/{e:?}"))?;
        let bytes = serde_json::to_vec(&output)?;
        assert_eq!(hash(&bytes), case.spec[4], "{op}");
        assert_eq!(case.spec[6], bytes.len());
        if op == 960 || op == 969 {
            assert_eq!(case.spec[8], 256);
        }
        for arm in 0..2 {
            let r = json!([
                case.spec[5][arm],
                case.spec[4],
                bytes.len(),
                case.spec[7],
                11
            ]);
            assert_eq!(case.verify(&r, arm, [8, 10])?, [8, 10, 11]);
            assert!(case.verify(&r, 1 - arm, [8, 10]).is_err());
            for k in 0..5 {
                let mut bad = r.clone();
                bad[k] = json!(0);
                assert!(case.verify(&bad, arm, [8, 10]).is_err());
            }
        }
        rows.push(json!([case.spec, samples]));
    }
    let trace = json!([hash(PROOF.1), publication(None)?, rows]);
    let pairs = verify(&trace)?;
    assert_eq!(pairs.len(), 10);
    assert!(
        pairs
            .iter()
            .all(|p| p.len() == 31 && p[0] == [0, 0, 100, 20, 70, 21])
    );
    for path in [
        "/0",
        "/1/1",
        "/1/7",
        "/2/9/0/8",
        "/2/1/0/3",
        "/2/0/0/4",
        "/2/7/0/5/0",
        "/2/8/1/29/1",
        "/2/3/1/10/2/0/2",
    ] {
        let mut bad = trace.clone();
        assert_ne!(bad.pointer(path), Some(&json!(0)));
        *bad.pointer_mut(path).unwrap() = json!(0);
        assert!(verify(&bad).is_err(), "{path}");
    }
    let mut reorder = trace.clone();
    reorder[2].as_array_mut().unwrap().swap(2, 3);
    assert!(verify(&reorder).is_err());
    let mut short = trace.clone();
    short[2][9][1].as_array_mut().unwrap().pop();
    assert!(verify(&short).is_err());
    Ok(())
}

#[test]
fn missing_zero_and_other_owner_are_not_interchangeable() -> Result<()> {
    for rev in [66, 72] {
        let bytes = fixture::answers(rev);
        let root = image::root(&bytes, rev)?;
        assert_eq!(root[2].as_array().unwrap().len(), 64);
        let changed = String::from_utf8(bytes.clone())?.replace("\"a2\"", "\"a3\"");
        assert!(image::root(changed.as_bytes(), rev).is_err());
        assert!(image::root(&bytes[..bytes.len() - 1], rev).is_err());
        assert!(image::root(&[bytes.as_slice(), b"\n"].concat(), rev).is_err());
    }
    Ok(())
}
