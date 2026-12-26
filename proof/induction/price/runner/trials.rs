type Group = (u64, u64, Vec<(u64, u8)>);

fn record(g: &Group, mode: bool) -> Vec<u8> {
    let (earned, has, items) = g;
    let mut v = u32::try_from(items.len()).unwrap().to_le_bytes().to_vec();
    if mode {
        v.extend(earned.to_le_bytes());
        v.extend(has.to_le_bytes());
    }
    for (n, flag) in items {
        v.extend(n.to_le_bytes());
        v.push(*flag);
    }
    v
}

fn group(g: &Group) -> String {
    let (earned, has, items) = g;
    format!("⟨{items:?},{earned},{has}⟩")
}

fn reply(actual: Result<Vec<u64>, [u64; 2]>) -> String {
    match actual {
        Ok(words) => format!(".ok {words:?}"),
        Err([code, position]) => format!(".error {code} {position}"),
    }
}

fn selected(a: &mut Channel, mode: bool, g: &Group) -> Result<Vec<u64>, [u64; 2]> {
    let (earned, has, items) = g;
    let query = if mode {
        json!({"call":"quote","args":[earned,has,items],"take":0})
    } else {
        json!({"call":"price","args":items,"take":0})
    };
    let held = a.tool(query);
    if let Some(e) = held.get("fault") {
        let abi: Value = serde_json::from_str(include_str!("../../../../abi.json")).unwrap();
        let n = abi["errors"]
            .as_array()
            .unwrap()
            .iter()
            .position(|v| v == e)
            .unwrap();
        return Err([n as u64, held["at"].as_u64().unwrap()]);
    }
    assert_eq!(held["n"], 1);
    assert!(held.get("data").is_none());
    let row = a.tool(json!({"get":held["ref"],"from":0,"take":1}));
    assert_eq!(row["ref"], held["ref"]);
    assert_eq!(row["data"].as_array().unwrap().len(), 1);
    Ok(from_value(row["data"][0].clone()).unwrap())
}

fn trials(a: &mut Channel, file: &mut File) -> usize {
    let m = u64::MAX;
    let groups: Vec<Group> = vec![
        (0, 0, vec![]),
        (0, 0, vec![(0, 0), (0, 1)]),
        (3, 10, vec![(4, 0), (5, 1)]),
        (5, 8, vec![(7, 1), (2, 0)]),
        (m, m, vec![(m, 1)]),
        (0, m, vec![(m / 2, 0), (1, 1)]),
        (0, 0, vec![(m / 2 + 1, 0)]),
        (4, 3, vec![]),
        (2, 3, vec![(1, 0), (1, 2)]),
        (0, 0, vec![(m, 1), (1, 1), (0, 2)]),
        (0, 0, vec![(m, 1), (0, 255), (1, 1)]),
        (0, 0, vec![(m, 1), (1, 1)]),
        (0, 0, vec![(m, 0), (1, 0)]),
    ];
    let mut cases = Vec::new();
    for (mode, id) in [(false, 67), (true, 68)] {
        for g in &groups {
            let data = a.packed(id, &record(g, mode));
            let ctx = selected(a, mode, g);
            if g.2.iter().all(|x| x.1 <= 1) {
                assert_eq!(data, ctx);
            }
            let x = group(g);
            cases.push(format!("⟨{mode},.packed [{x}],{}⟩", reply(data)));
            cases.push(format!("⟨{mode},.context {x},{}⟩", reply(ctx)));
        }
        for ids in [
            vec![],
            vec![2, 3, 0],
            vec![2, 0, 8, 9],
            vec![1, 2, 11, 8],
            vec![3, 6, 2],
            vec![2, 7, 9],
        ] {
            let bytes = ids
                .iter()
                .flat_map(|&i| record(&groups[i], mode))
                .collect::<Vec<_>>();
            let values = ids.iter().map(|&i| group(&groups[i])).collect::<Vec<_>>();
            let actual = reply(a.packed(id, &bytes));
            cases.push(format!("⟨{mode},.packed [{}],{actual}⟩", values.join(",")));
        }
    }
    writeln!(
        file,
        "def trials : List Trial := [\n{}\n]",
        cases.join(",\n")
    )
    .unwrap();
    cases.len()
}

fn pages(a: &mut Channel, inputs: &[[u64; 4]], expected: &[[u64; 2]]) -> usize {
    let held = a.tool(json!({"call":"price_step","args":inputs,"take":0}));
    assert_eq!(held["n"], expected.len());
    assert!(held.get("data").is_none());
    let mut request = json!({"get":held["ref"],"from":0});
    let mut index = 0;
    let mut pages = 0;
    loop {
        request["take"] = json!(12);
        let page = a.tool(request);
        assert_eq!(page["ref"], held["ref"]);
        let rows: Vec<[u64; 2]> = from_value(page["data"].clone()).unwrap();
        assert!(!rows.is_empty() && rows.len() <= 12);
        let end = index + rows.len();
        assert_eq!(rows, expected[index..end]);
        pages += 1;
        index = end;
        let Some(next) = page.get("next") else { break };
        assert_eq!(next["from"], index);
        assert_eq!(next["get"], held["ref"]);
        request = next.clone();
    }
    assert_eq!(index, expected.len());
    let test = a.tool(json!({"get":held["ref"],"from":63,"take":2}));
    assert_eq!(test["data"], json!(expected[63..65]));
    let items = a.tool(json!({"call":"price_step","args":[[2,0,0,1],[4,1,0,1]],"take":0}));
    let price = a.tool(json!({"call":"price","args":{"get":items["ref"]},"take":1}));
    assert_eq!(price["data"], json!([[6, 2]]));
    pages
}
