fn wrap_search(data: &[u8]) -> Vec<u8> {
    let mut frame = wrap(data);
    frame[6] = 18;
    frame
}

#[derive(Default)]
struct Evidence {
    records: Vec<Value>,
    pages: usize,
    bytes: usize,
    metrics: Value,
}

fn add(market: &Market<'_>, seed: &Seed, events: &str) -> Seed {
    add_checked(market, seed, events, |_| json!({"added":1}))
}

fn add_checked(
    market: &Market<'_>,
    seed: &Seed,
    events: &str,
    answer: impl Fn(usize) -> Value,
) -> Seed {
    let mut input = String::new();
    for line in events.lines() {
        writeln!(input, "add {line}").unwrap();
    }
    let mut expected = seed.clone();
    expected[1].extend(events.as_bytes());
    for wt in [
        market.lab.wtn.as_path(),
        market.linked,
        &market.pinned.as_ref().unwrap().0,
    ] {
        let dir = Root::new(seed);
        let replies = dir.batch(wt, &input);
        for (i, entry) in replies.iter().enumerate() {
            assert_eq!(entry, &answer(i), "{i}");
        }
        assert_eq!(dir.read(), expected);
    }
    expected
}

fn orders(market: &Market<'_>, cases: &Trials, seed: &Seed, proof: &str, other: &str) -> Seed {
    let [a, b, c, d, e, f, g] = &cases.jobs;
    let [va, vb, vc, vd, ve, vf, vg] = cases.amounts;
    let [grant, deposit] = cases.funds;
    let [pool, buyer, maker, second] = [1, 2, 3, 4].map(|i| market.lab.actor(i));
    let events = format!(
        "offer {a} {buyer} {va} {maker} {proof}\ngrant {second} {grant}\ndeposit {second} {deposit}\noffer {b} {second} {vb} {maker} {proof}\noffer {c} {pool} {vc} {proof}\noffer {d} {maker} {vd} {proof}\noffer {e} {pool} {ve} {second} {proof}\noffer {f} {pool} {vf}\noffer {g} {pool} {vg} {other}\n"
    );
    add(market, seed, &events)
}

fn dense(market: &Market<'_>, cases: &Trials, seed: &Seed, proof: &str, other: &str) -> Seed {
    let [skip, hits, big, small, deposit] = cases.scale;
    let [miss, hit] = &cases.labels;
    let payer = market.lab.actor(4);
    let maker = market.lab.actor(cases.maker);
    let mut events = format!("deposit {payer} {deposit}\n");
    for i in 0..skip {
        writeln!(events, "offer {miss}{i:03} {payer} {big} {other}").unwrap();
    }
    for i in 0..hits {
        let owner = if i % 2 == 1 {
            format!(" {maker}")
        } else {
            String::new()
        };
        writeln!(events, "offer {hit}{i:03} {payer} {small}{owner} {proof}").unwrap();
    }
    add(market, seed, &events)
}

fn rejects(market: &Market<'_>, seed: &Seed, base: Search<'_>, legacy: &str) -> usize {
    let mut faults = 0;
    let mut reject = |packet: &[u8], code: u32, index: usize| {
        let dir = Root::new(seed);
        let paths = NAMES.map(|name| dir.0.join(name));
        let out = pinned(
            &dir,
            paths.each_ref().map(|p| Some(p.as_path())),
            &market.lab.program,
            &["3", &base.role.to_string(), "1"],
            packet,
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
    let good = base.packet(seed);
    for (pos, index) in [(12, 2), (44, 0), (76, 1)] {
        let mut corrupt = good.clone();
        corrupt[pos] ^= 1;
        reject(&corrupt, 31, index);
    }
    for (pos, value, code, index) in [
        (0, 0, 4, 0),
        (0, 129, 4, 0),
        (1, 0, 26, 0),
        (1, 1 << 53, 26, 0),
        (1, (1 << 53) - 127, 26, 127),
        (2, 0, 26, 0),
        (2, 65, 26, 0),
        (3, 2, 26, 0),
        (4, 1_000_000_001, 26, 0),
    ] {
        let mut changed = base;
        changed.opts[pos] = value;
        reject(&changed.packet(seed), code, index);
    }
    for cursor in ["x", "0000000000 ", "123456789A p", "9999999959 absent"] {
        reject(&Search { cursor, ..base }.packet(seed), 26, 0);
    }
    for drop in [1, 3, 6, 12, 17] {
        reject(&wrap_search(&good[12..good.len() - drop]), 27, 0);
    }
    reject(
        &wrap_search(&[&good[12..], &[0]].concat()),
        27,
        base.opts[0] as usize,
    );
    let admission: Value = serde_json::from_slice(ADMISSION).unwrap();
    let bad: Vec<Vec<u8>> = serde_json::from_value(admission["rejected"].clone()).unwrap();
    for bytes in bad {
        let mut content = good[12..].to_vec();
        content[100..102].copy_from_slice(&(bytes.len() as u16).to_le_bytes());
        content.splice(102..102 + base.source.len(), bytes);
        reject(&wrap_search(&content), 26, 0);
    }
    let mut marker = good.clone();
    marker[113] ^= 0x80;
    reject(&marker, 26, 0);
    let mut archived = Search {
        source: legacy,
        ..base
    }
    .packet(seed);
    reject(&archived, 26, 0);
    archived[113] ^= 0x80;
    reject(&archived, 26, 0);
    let dir = Root::new(seed);
    let (bad, _) = dir.run(&market.lab.program, &["3", "3"], &good, false);
    assert_eq!(bad.status.code(), Some(1));
    assert!(bad.stdout.is_empty());
    assert_eq!(bad.stderr, b"[-1,18,0]\n");
    assert_eq!(&dir.read(), seed);
    faults + 1
}

pub(crate) fn current(lab: &Lab, version: u8) -> Value {
    assert!(lab.linked.is_none());
    let before = lab.stamp();
    let config: Scenario = serde_json::from_slice(CASES).unwrap();
    let format = serde_json::from_slice(FORMAT).unwrap();
    let bound = candidate(&config.env).unwrap();
    assert_eq!(bound.0, lab.wtn);
    assert_eq!(bound.1, before[0]);
    let market = Market {
        lab,
        linked: &lab.wtn,
        pinned: Some(bound),
        spec: &format,
        cases: config,
    };
    let mut result = match version {
        25 => purchase::confirmation::follow::current::verify(&market),
        26 => purchase::confirmation::follow::approved::verify(&market),
        _ => unreachable!(),
    };
    assert_eq!(before, lab.stamp());
    result["loaded"] = json!([before[0], before[1]]);
    result
}
