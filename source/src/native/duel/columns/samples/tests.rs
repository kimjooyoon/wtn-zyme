use super::*;

#[test]
fn trial_path_is_an_alias_only_when_the_costs_and_source_match() -> Result<()> {
    let rows: Vec<Row> = (0..31)
        .map(|i| [i, i % 2, 200 + i, 2048, 80, 256])
        .collect();
    let pair: Vec<_> = rows
        .iter()
        .map(|[i, o, a, b, c, d]| json!([i, o, 0, [1, 1, a, b, 0], [1, 1, c, d, 0]]))
        .collect();
    let trial = |id: &str, path: &str| crate::plan::Trial {
        batch: json!([id, 0, 0, 0, 0, 0, 0, pair]),
        detail: json!({"spread":[300,[[path]],[]]}),
        blocked: vec![],
    };
    let mut index = Index::default();
    index.insert(
        "columns",
        "a",
        "/ledger/raw/columns/2/1/1",
        &rows,
        "cold_process",
    )?;
    let mut wrong = trial("a", "/ledger/raw/columns/2/1/1");
    wrong.batch[7][6][3][2] = json!(211);
    assert!(index.bind(&[wrong]).is_err());
    assert!(
        index
            .bind(&[trial("a", "/ledger/raw/columns/2/0/1")])
            .is_err()
    );
    index.bind(&[
        trial("a", "/ledger/raw/columns/2/1/1"),
        trial("b", "/ledger/raw/paired/2"),
    ])?;
    let head = json!([["source", ["hash", 17, 1], "arm64_linux", "ledger"]]);
    for (id, path) in [
        ("a", "/ledger/raw/columns/2/1/1"),
        ("b", "/ledger/raw/paired/2"),
    ] {
        let q = json!(["trial", id, 12]);
        let answer = index.query(q.as_array().unwrap(), Some(&head)).unwrap();
        assert_eq!(answer[1][4], path);
        assert_eq!(answer[3], json!(rows[12]));
    }
    Ok(())
}

#[test]
fn identities_bind_to_their_own_record_even_when_orders_differ() {
    let left: Vec<_> = (0..31u64)
        .map(|i| [i, i % 2, 201 + i, 4096, 311 + i, 8192])
        .collect();
    let mut right = left.clone();
    right[30][5] = 8191;
    let cold = delta::encode(&left).unwrap();
    let resident = delta::encode(&right).unwrap();
    let raw = json!({"columns":[0,0,[[["x"],cold],[["held"],[[0,0,1,2,3,4]]]],0,
            [null,[["z"],["x"]],[[1,resident],[0,left]]]]});
    let index = Index::build(&raw).unwrap();
    let head = json!([["source", ["hash", 17, 1], "arm64_linux", "ledger"]]);
    let ask = |v: Value| index.query(v.as_array().unwrap(), Some(&head));
    let full = ask(json!(["columns", "x"])).unwrap();
    assert_eq!(full.len(), 34);
    assert_eq!(full[33], json!(left[30]));
    let one = ask(json!(["resident", "x", 30])).unwrap();
    assert_eq!(one[3], json!(right[30]));
    assert_eq!(one[1][4], "/ledger/raw/columns/4/2/0/1");
    assert_eq!(one[0], head[0]);
    assert!(
        index
            .query(json!(["columns", "x"]).as_array().unwrap(), None)
            .is_none()
    );
    for k in [
        json!(["columns", "held"]),
        json!(["columns", "z"]),
        json!(["columns", "x", -1]),
        json!(["columns", "x", 31]),
        json!(["columns", "x", "1"]),
        json!(["resident", "x", 0, 1]),
    ] {
        assert!(ask(k).is_none());
    }
    let mut dup = raw;
    dup["columns"][4][1][0][0] = json!("x");
    assert!(Index::build(&dup).is_err());
}
