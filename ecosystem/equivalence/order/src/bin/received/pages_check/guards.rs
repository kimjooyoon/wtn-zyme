fn guards(
    market: &Market<'_>,
    seed: &Seed,
    base: Query<'_>,
    legacy: &str,
    seen: &mut Witness,
) -> usize {
    let mut faults = 0;
    let mut reject = |wire: &[u8], code: u32, index: usize| {
        let dir = Root::new(seed);
        let files = NAMES.map(|name| dir.0.join(name));
        let out = pinned(
            &dir,
            files.each_ref().map(|path| Some(path.as_path())),
            &market.lab.program,
            &["3", &base.actor.to_string(), "1"],
            wire,
        );
        assert_eq!(out.status.code(), Some(1), "{faults}");
        assert!(out.stdout.is_empty());
        assert_eq!(
            out.stderr,
            format!("[-1,{code},{index}]\n").as_bytes(),
            "{faults}"
        );
        assert_eq!(&dir.read(), seed);
        faults += 1;
    };
    let good = base.encode(seed);
    for (offset, key) in [(12, 2), (44, 0), (76, 1)] {
        let mut invalid = good.clone();
        invalid[offset] ^= 1;
        reject(&invalid, 31, key);
    }
    for (query, code, index) in [
        (Query { pages: 0, ..base }, 4, 0),
        (Query { pages: 129, ..base }, 4, 0),
        (Query { first: 0, ..base }, 26, 0),
        (
            Query {
                first: 1 << 53,
                ..base
            },
            26,
            0,
        ),
        (
            Query {
                first: (1 << 53) - 127,
                ..base
            },
            26,
            127,
        ),
        (
            Query {
                budget: (1 << 20) + 1,
                ..base
            },
            26,
            0,
        ),
        (Query { op: 3, ..base }, 26, 0),
        (Query { same: 2, ..base }, 26, 0),
        (Query { ids: &[], ..base }, 4, 0),
        (
            Query {
                ids: &[legacy],
                ..base
            },
            26,
            0,
        ),
        (
            Query {
                ids: &["a", legacy],
                pages: 1,
                budget: 1,
                ..base
            },
            26,
            1,
        ),
        (
            Query {
                ids: &["a"; 257],
                ..base
            },
            4,
            0,
        ),
    ] {
        reject(&query.encode(seed), code, index);
    }
    for cut in [1, 2, 3, 6, 8, 16] {
        reject(&wrap20(&good[12..good.len() - cut]), 27, 0);
    }
    reject(
        &wrap20(&[&good[12..], &[0]].concat()),
        27,
        base.pages as usize,
    );
    let mut marked = good.clone();
    marked[113] ^= 0x80;
    reject(&marked, 26, 0);
    let admission: Value = serde_json::from_slice(ADMISSION).unwrap();
    let invalid: Vec<Vec<u8>> = serde_json::from_value(admission["rejected"].clone()).unwrap();
    for id in invalid {
        let mut data = good[12..].to_vec();
        data[100..102].copy_from_slice(&(id.len() as u16).to_le_bytes());
        data.splice(102..102 + base.ids[0].len(), id);
        reject(&wrap20(&data), 26, 0);
    }
    let mut values = Query {
        ids: &["a", "b", "a"],
        ..base
    }
    .encode(seed);
    let n = values.len();
    values[n - 2] = 0;
    reject(&values, 26, 1);
    values[n - 2] = 2;
    reject(&values, 26, 1);
    values[n - 2] = 1;
    values[117] = b'a';
    reject(&values, 26, 1);
    let long = "x".repeat(500);
    let query = Query {
        ids: &[&long],
        ..base
    };
    let reply = query.compare(market, seed, seen, false);
    let bytes = serde_json::to_vec(&reply[0]["structuredContent"]["items"][0])
        .unwrap()
        .len();
    let raw = serde_json::to_vec(&json!({"id":base.first,"jsonrpc":"2.0","result":reply[0]}))
        .unwrap()
        .len()
        + 1;
    let edge = 1 + ((1usize << 18) - raw) / (bytes + 1);
    assert!((1..256).contains(&edge));
    let long_ids = vec![long.as_str(); edge + 1];
    let passing = Query {
        ids: &long_ids[..edge],
        ..base
    }
    .compare(market, seed, seen, false);
    assert_eq!(
        passing[0]["structuredContent"]["items"]
            .as_array()
            .unwrap()
            .len(),
        edge
    );
    reject(
        &Query {
            ids: &long_ids,
            ..base
        }
        .encode(seed),
        4,
        0,
    );
    let chunked = Query {
        ids: &long_ids,
        budget: ((bytes + 1) * 2 + 1) as u32,
        ..base
    };
    let per_page = raw + bytes + 1 + br#","next_index":2"#.len();
    let mut total = 0;
    let over = (0..128)
        .find(|i| {
            total += per_page + (base.first + i).ilog10() as usize - base.first.ilog10() as usize;
            total > 1 << 18
        })
        .unwrap() as usize;
    assert!(over < 128 && over * 2 < long_ids.len());
    reject(&chunked.encode(seed), 4, over);
    let dir = Root::new(seed);
    let (out, _) = dir.run(
        &market.lab.program,
        &["3", &base.actor.to_string()],
        &good,
        false,
    );
    assert_eq!(out.status.code(), Some(1));
    assert!(out.stdout.is_empty());
    assert_eq!(out.stderr, b"[-1,18,0]\n");
    assert_eq!(&dir.read(), seed);
    faults + 1
}
