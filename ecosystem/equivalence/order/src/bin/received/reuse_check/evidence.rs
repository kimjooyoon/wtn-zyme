#[derive(Default)]
struct Evidence {
    paid: usize,
    denied: usize,
    entries: usize,
    reads: usize,
    bytes: usize,
    hashes: Vec<Value>,
}

fn compare_read(
    market: &Market<'_>,
    seed: &Seed,
    actor: usize,
    wire: &[u8],
    rpc: &[u8],
) -> Vec<Value> {
    let dir = Root::new(seed);
    let raw = held(
        &dir,
        &market.lab.program,
        &["3", &actor.to_string(), "1"],
        wire,
    );
    assert_eq!(&dir.read(), seed);
    let who = market.lab.actor(actor);
    let wt = &market.pinned.as_ref().unwrap().0;
    let public = Root::new(seed);
    let expected = held(
        &public,
        wt,
        &[".", "mcp", "--market-fds", "8", "9", "--as", who],
        rpc,
    );
    assert_eq!(body(&expected), raw);
    assert_eq!(&public.read(), seed);
    lines(&raw)
}

fn readback(
    market: &Market<'_>,
    seed: &Seed,
    actor: usize,
    permit: &Permit<'_>,
    paid: &Value,
) -> usize {
    let mut list = Vec::new();
    for &key in &permit.targets {
        list.extend([(2, key), (1, key)]);
    }
    let frame = frame(seed, &list);
    let query = market.spec.request(&list, true);
    let rows = compare_read(market, seed, actor, &frame, &query);
    assert_eq!(rows.len(), list.len());
    let (pairs, tail) = rows.as_chunks::<2>();
    assert!(tail.is_empty());
    for pair in pairs {
        assert_eq!(pair[0]["result"]["structuredContent"]["phase"], "paid");
        assert_eq!(
            pair[1]["result"]["structuredContent"]["value"],
            market.lab.host["order"][6]
        );
    }
    let keys: Vec<_> = permit
        .targets
        .iter()
        .map(|s| (s.as_bytes(), !s.is_ascii()))
        .collect();
    let packet = earn_check::packet(seed, &keys, &[(4, 0, (0..keys.len() as u8).collect())]);
    let query = rpc([(
        call(0),
        "earnings",
        json!({"who":permit.who,"ids":permit.targets,"summary":true,"cost":0}),
    )]);
    let income = compare_read(market, seed, actor, &packet, &query);
    assert_eq!(income.len(), 1);
    for key in ["gross", "fee", "earned", "free", "net"] {
        assert_eq!(income[0]["result"]["structuredContent"][key], paid[key]);
    }
    rows.len() + income.len()
}

fn trial(
    market: &Market<'_>,
    seed: &Seed,
    actor: usize,
    permit: &Permit<'_>,
    paid: bool,
    evidence: &mut Evidence,
) -> (Value, Seed) {
    let mut expected = seed.clone();
    if paid {
        expected[1].extend(permit.events().as_bytes());
    }
    let root = Root::new(seed);
    let pending = Pending::prepare(market, actor, seed, &root, permit.clone());
    let token = pending.binding.clone();
    let out = pending.commit(&root, seed, permit).unwrap();
    let files = root.read();
    assert_eq!(files, expected);
    let request = permit.rpc();
    for peer in [market.lab.wtn.as_path(), market.linked] {
        let dir = Root::new(seed);
        let wt = dir.query(peer, &[".", "mcp", "--as", permit.who], &request);
        assert_eq!(body(&wt), out, "{}", permit.call);
        assert_eq!(dir.read(), expected);
    }
    let public = Root::new(seed);
    let wt = held(
        &public,
        &market.pinned.as_ref().unwrap().0,
        &[".", "mcp", "--market-fds", "8", "9", "--as", permit.who],
        &request,
    );
    assert_eq!(body(&wt), out);
    assert_eq!(public.read(), expected);
    evidence.hashes.push(json!([
        token,
        deals::hash(&request),
        deals::hash(&out),
        deals::hash(&expected[1])
    ]));
    evidence.bytes += out.len();
    let row = lines(&out).remove(0);
    assert_eq!(row["result"]["isError"] == true, !paid);
    let data = &row["result"]["structuredContent"];
    if paid {
        evidence.paid += 1;
        evidence.entries += permit.targets.len();
        evidence.reads += readback(market, &expected, actor, permit, data);
    } else {
        evidence.denied += 1;
        assert!(data.is_null());
    }
    (data.clone(), files)
}

fn guards(market: &Market<'_>, seed: &Seed, actor: usize, permit: &Permit<'_>) -> usize {
    let pending = |dir: &Root| Pending::prepare(market, actor, seed, dir, permit.clone());
    for i in 0..5 {
        let dir = Root::new(seed);
        let mut other = permit.clone();
        let prepared = pending(&dir);
        match i {
            0 => other.who = market.lab.actor(2),
            1 => other.targets.reverse(),
            2 => other.minimum = None,
            3 => other.floor = None,
            _ => other.source = other.targets[0],
        }
        assert_eq!(prepared.commit(&dir, seed, &other), Err(18));
        assert_eq!(&dir.read(), seed);
    }
    let dir = Root::new(seed);
    let prepared = pending(&dir);
    dir.add(&market.lab.wtn, "deposit pool 1");
    let drift = dir.read();
    assert_ne!(&drift, seed);
    assert_eq!(prepared.commit(&dir, seed, permit), Err(31));
    assert_eq!(dir.read(), drift);
    let dir = Root::new(seed);
    let prepared = pending(&dir);
    let prior = pending(&dir);
    prepared.commit(&dir, seed, permit).unwrap();
    let posted = dir.read();
    assert_ne!(&posted, seed);
    assert_eq!(prior.commit(&dir, seed, permit), Err(31));
    assert_eq!(dir.read(), posted);
    let dir = Root::new(seed);
    let prepared = pending(&dir);
    market.lab.publish(
        &dir,
        2,
        "review2",
        market.lab.host["questions"][0][2].as_str().unwrap(),
    );
    let drift = dir.read();
    assert_ne!(drift[0], seed[0]);
    assert_eq!(drift[1], seed[1]);
    assert_eq!(prepared.commit(&dir, seed, permit), Err(31));
    assert_eq!(dir.read(), drift);
    for name in NAMES {
        let dir = Root::new(seed);
        let prepared = pending(&dir);
        let other = Root::new(seed);
        fs::rename(other.0.join(name), dir.0.join(name)).unwrap();
        assert_eq!(&dir.read(), seed);
        assert_eq!(prepared.commit(&dir, seed, permit), Err(31));
        assert_eq!(&dir.read(), seed);
    }
    let dir = Root::new(seed);
    let other = Root::new(seed);
    assert_eq!(pending(&dir).commit(&other, seed, permit), Err(31));
    assert_eq!(&dir.read(), seed);
    assert_eq!(&other.read(), seed);
    let mut count = 11;
    let mut reject = |packet: &[u8], code: u32, at: usize| {
        let root = Root::new(seed);
        let paths = NAMES.map(|name| root.0.join(name));
        let out = pinned(
            &root,
            paths.each_ref().map(|p| Some(p.as_path())),
            &market.lab.program,
            &["3", &actor.to_string(), "1"],
            packet,
        );
        assert_eq!(out.status.code(), Some(1), "{count}");
        assert!(out.stdout.is_empty());
        assert_eq!(
            out.stderr,
            format!("[-1,{code},{at}]\n").as_bytes(),
            "{count}"
        );
        assert_eq!(&root.read(), seed);
        count += 1;
    };
    let valid = permit.packet(seed);
    let k = valid.len() - permit.targets.len() - 1;
    for (p, value, code, at) in [
        (12, valid[12] ^ 1, 31, 2),
        (44, valid[44] ^ 1, 31, 0),
        (76, valid[76] ^ 1, 31, 1),
        (108, 65, 4, 0),
        (k - 17, 4, 26, 0),
        (k - 17, 0, 26, 0),
        (k, 255, 26, 0),
        (k + 2, 255, 26, 1),
        (k + 2, valid[k + 1], 26, 2),
        (113, valid[113] ^ 0x80, 26, 0),
    ] {
        let mut bad = valid.clone();
        bad[p] = value;
        reject(&bad, code, at);
    }
    for value in [64_000_000_001, u64::MAX] {
        let mut bad = permit.clone();
        bad.minimum = Some(value);
        reject(&bad.packet(seed), 26, 0);
        bad.minimum = None;
        bad.floor = Some(value);
        reject(&bad.packet(seed), 26, 0);
    }
    reject(&wrap19(&valid[12..valid.len() - 1]), 27, 0);
    reject(
        &wrap19(&[&valid[12..], &[1]].concat()),
        27,
        permit.targets.len(),
    );
    count
}
