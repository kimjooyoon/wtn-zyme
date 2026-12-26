fn skipped(market: &Market<'_>, proof: &mut Evidence) -> (Approval, Seed) {
    let room=Root::new(&[b"product low by mill gives item cost=4\nproduct alt by lee gives item cost=7\nneed box by mina wants item\n".to_vec(),
        b"deposit mina 100\ndeposit mill 100\noffer old.low mina 4 mill\nday\nday\ncancel old.low mina\n".to_vec()]);
    let before = room.read();
    let denied = limited(
        market,
        &room,
        100,
        "mina",
        &rpc([(1, "quote", json!({"need":"box"}))]),
    );
    let record = lines(body(&denied)).remove(0);
    assert_eq!(record["result"]["isError"], true);
    assert_eq!(
        record["result"]["_meta"]["io.github.kimjooyoon/buyerRemaining"],
        92
    );
    assert!(
        record["result"]["content"][0]["text"]
            .as_str()
            .unwrap()
            .ends_with("lee needs 28 for the bond, and has 0")
    );
    assert_eq!(room.read(), before);
    room.add(&market.pinned.as_ref().unwrap().0, "deposit lee 40");
    let mut saved = Approval::default();
    let quote = saved.quote(market, &room, 100, "mina", "box");
    let fields = &quote["offers"];
    assert_eq!(fields.as_array().unwrap().len(), 2);
    assert_eq!(saved.args["ids"], json!(["box.alt"]));
    assert!(
        fields
            .as_array()
            .unwrap()
            .iter()
            .any(|row| row.as_str().unwrap().starts_with('#'))
    );
    saved.submit(
        market,
        &room,
        100,
        "mina",
        json!({"need":"box","quote_id":quote["quote_id"]}),
    );
    let seed = room.read();
    let mut expected = saved.seed.clone();
    for line in fields.as_array().unwrap() {
        expected[1].extend(line.as_str().unwrap().as_bytes());
        expected[1].push(b'\n');
    }
    assert_eq!(seed, expected);
    let base = Request {
        args: &saved.args,
        mode: 2,
        actor: 2,
        first: 15,
    };
    let result = base.compare(market, &seed, "not_paid", proof, false);
    assert!(result.results.is_empty());
    let mut omit = saved.args.clone();
    omit["purchase"]["offers"]
        .as_array_mut()
        .unwrap()
        .retain(|s| !s.as_str().unwrap().starts_with('#'));
    Request {
        args: &omit,
        ..base
    }
    .compare(market, &seed, "changed_terms", proof, false);
    assert_eq!(room.read(), seed);
    let denied = single(
        market,
        &room,
        0,
        "mina",
        "ledger_head",
        json!({"since":deals::hash(&saved.seed[1])}),
    );
    assert_eq!(denied["unchanged"], false);
    assert_eq!(denied["revision"], deals::hash(&seed[1]));
    assert_eq!(room.read(), seed);
    (saved, seed)
}

fn guards(
    market: &Market<'_>,
    seed: &Seed,
    prior: &Seed,
    base: Request<'_>,
    seen: &mut Evidence,
) -> usize {
    let host = &market.lab.host;
    let mut n = 0;
    let mut reject = |wire: &[u8], code: u32, i: usize| {
        let dir = Root::new(seed);
        let files = NAMES.map(|name| dir.0.join(name));
        let out = pinned(
            &dir,
            files.each_ref().map(|p| Some(p.as_path())),
            &market.lab.program,
            &["3", "2", "1"],
            wire,
        );
        assert_eq!(out.status.code(), Some(1), "{n}");
        assert!(out.stdout.is_empty());
        assert_eq!(out.stderr, format!("[-1,{code},{i}]\n").as_bytes(), "{n}");
        assert_eq!(&dir.read(), seed);
        n += 1;
    };
    let full = base.wire(host, seed, true);
    reject(&base.wire(host, prior, true), 31, 1);
    for (pos, index) in [(12, 2), (44, 0), (76, 1)] {
        let mut changed = full.clone();
        changed[pos] ^= 1;
        reject(&changed, 31, index);
    }
    let ids = base.args["ids"].as_array().unwrap();
    let count = ids.len();
    let start = 112
        + ids
            .iter()
            .map(|id| id.as_str().unwrap().len() + 2)
            .sum::<usize>();
    let mode = start + count + 8;
    let header = mode + 41;
    let term = header + 2;
    assert_eq!(full[term], 2);
    for (i, value, code, index) in [
        (108, 0, 4, 0),
        (108, 129, 4, 0),
        (start, 255, 26, 0),
        (start + 1, 0, 26, 1),
        (mode, 3, 26, 0),
        (mode - 8, 0, 26, 0),
        (header, 0, 4, 0),
        (header + 1, 1, 4, 0),
        (term, 4, 26, 0),
        (term + 1, 255, 26, 0),
        (term + 2, 0, 26, 0),
        (term + 3, 9, 26, 0),
    ] {
        let mut changed = full.clone();
        changed[i] = value;
        reject(&changed, code, index);
    }
    for cut in [1, 4, 12, 42, 132] {
        reject(&wrap22(&full[12..full.len() - cut]), 27, 0);
    }
    reject(&wrap22(&[&full[12..], &[1]].concat()), 27, count);
    reject(
        &Request {
            first: (1 << 53) - 1,
            ..base
        }
        .wire(host, seed, true),
        26,
        1,
    );
    for line in ["", "\n", "offer x\npay x", "abc\r", "\0"] {
        let mut args = base.args.clone();
        args["purchase"]["offers"][0] = line.into();
        reject(
            &Request {
                args: &args,
                ..base
            }
            .wire(host, seed, false),
            26,
            0,
        );
    }
    let classes: Value = serde_json::from_slice(ADMISSION).unwrap();
    let bytes: Vec<Vec<u8>> = serde_json::from_value(classes["rejected"].clone()).unwrap();
    for id in bytes {
        let mut data = full[12..].to_vec();
        data[100..102].copy_from_slice(&(id.len() as u16).to_le_bytes());
        data.splice(102..102 + ids[0].as_str().unwrap().len(), id);
        reject(&wrap22(&data), 26, 0);
    }
    let old: Value = serde_json::from_slice(super::super::super::super::DATA).unwrap();
    let name = old["ids"][0].as_str().unwrap();
    assert!(!name.is_ascii());
    for line in [
        format!("{name} kit.p16 mina 4 mill"),
        format!("offer {name} mina 4 mill"),
        format!("offer kit.p16 {name} 4 mill"),
        format!("offer kit.p16 mina 4 {name}"),
        format!("offer kit.p16 mina 4 mill {name}"),
    ] {
        let mut args = base.args.clone();
        args["purchase"]["offers"][0] = line.into();
        let raw = Request {
            args: &args,
            ..base
        }
        .wire(host, seed, false);
        reject(&raw, 26, 0);
    }
    let mut malformed = base.wire(host, seed, false);
    assert_eq!(malformed[term], 0);
    malformed[term + 3] = 0xff;
    reject(&malformed, 26, 0);
    let mut legacy = json!({"ids":[name],"purchase":{"v":1,"free":0,"offers":[format!("offer {name} mina 4 mill")]}});
    digest(&mut legacy);
    let check = Request {
        args: &legacy,
        ..base
    };
    reject(&check.wire(host, seed, true), 26, 0);
    let mut marker = check.wire(host, seed, true);
    marker[113] ^= 0x80;
    reject(&marker, 26, 0);
    let archived = add(
        market,
        seed,
        &format!("offer {name} mina 4 mill\nclaim {name} mill 544158\naccept {name} mina\n"),
    );
    let result = check.compare(market, &archived, "paid", seen, false);
    assert_eq!(
        result.results[0]["result"]["structuredContent"]["value"],
        "TAX"
    );
    n
}
