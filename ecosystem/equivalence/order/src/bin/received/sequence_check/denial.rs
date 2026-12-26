fn denial(market: &Market<'_>, seed: &Seed, kit: &Kit, saved: &Approval) -> usize {
    let anchor = saved.anchor.as_ref().unwrap();
    let pins = pins(seed);
    let valid = anchor.sequence(pins, 1, 2, &[], [1, 1]).unwrap();
    let mut faults = 0;
    let mut reject =
        |data: &[u8], actor: &str, transport: &str, prefix: &[u8], code: u32, index: usize| {
            let root = Root::new(seed);
            let names = NAMES.map(|name| root.0.join(name));
            let out = pinned(
                &root,
                names.each_ref().map(|p| Some(p.as_path())),
                &market.lab.program,
                &["3", actor, transport],
                data,
            );
            assert_eq!(out.status.code(), Some(1));
            assert_eq!(out.stderr, format!("[-1,{code},{index}]\n").as_bytes());
            assert_eq!(out.stdout, prefix);
            assert_eq!(&root.read(), seed);
            writer(&root);
            faults += 1;
        };
    for (i, v, code, at) in [
        (6, 24, 31, 2),
        (12, valid[12] ^ 1, 31, 2),
        (44, valid[44] ^ 1, 31, 0),
        (76, valid[76] ^ 1, 31, 1),
        (108, 0, 4, 0),
        (110, 0, 4, 0),
        (111, 2, 26, 0),
        (112, 0, 26, 0),
        (120, 3, 26, 0),
        (121, valid[121] ^ 1, 31, 5),
    ] {
        let mut changed = valid.clone();
        changed[i] = v;
        reject(&changed, "2", "3", &[], code, at);
    }
    for n in [0, 1, 3, 4, 109, 111, valid.len() - 1] {
        reject(&valid[..n], "2", "3", &[], 27, 0);
    }
    for suffix in [&[0][..], &valid] {
        reject(&[valid.as_slice(), suffix].concat(), "2", "3", &[], 27, 0);
    }
    for transport in ["1", "2"] {
        reject(&valid, "2", transport, &[], 27, 0);
    }
    reject(
        &anchor.frame(pins, 1, 2, &[]).unwrap(),
        "2",
        "3",
        &[],
        27,
        0,
    );
    let root = Root::new(seed);
    let first = (1u64 << 53) - (kit.ids.len() as u64 + 2);
    let read = |id| {
        rpc(metadata(
            &saved.args,
            id,
            &deals::hash(&seed[1]),
            kit,
            kit.ids.len(),
        ))
    };
    for left in [0, 1, kit.ids.len() as u64 + 1] {
        let start = first - left;
        let raw = limited(market, &root, 0, "mina", &read(start));
        let short = anchor.sequence(pins, start, 2, &[], [1, 1]).unwrap();
        reject(&short, "2", "3", body(&raw), 26, left as usize);
    }
    let prior = limited(
        market,
        &root,
        0,
        "lee",
        &rpc([(1, "receipts", saved.args.clone())]),
    );
    assert_eq!(
        checked(lines(body(&prior)).remove(0))["purchase"]["reason"],
        "wrong_terms"
    );
    reject(&valid, "4", "3", body(&prior), 18, 0);
    assert_eq!(&root.read(), seed);
    faults
}

fn interrupted(
    market: &Market<'_>,
    seed: &Seed,
    kit: &Kit,
    saved: &Approval,
    [change, code, at]: [u8; 3],
) {
    let anchor = saved.anchor.as_ref().unwrap();
    let bytes = anchor.sequence(pins(seed), 1, 2, &[], [255, 1]).unwrap();
    let root = Root::new(seed);
    let mut child = Peer::launch(&root, &market.lab.program, &["3", "2", "3"]);
    child.stdin.take().unwrap().write_all(&bytes).unwrap();
    let mut first = [0];
    child
        .stdout
        .as_mut()
        .unwrap()
        .read_exact(&mut first)
        .unwrap();
    assert_eq!(first, [b'{']);
    let mut after = seed.clone();
    match change {
        0 => {
            let mut seller = Peer::launch(
                &root,
                &market.pinned.as_ref().unwrap().0,
                &[".", "batch", "-"],
            );
            seller
                .stdin
                .take()
                .unwrap()
                .write_all(b"add deposit mina 1\n")
                .unwrap();
            let done = seller.wait_with_output().unwrap();
            assert!(done.status.success() && done.stderr.is_empty());
            assert_eq!(lines(&done.stdout), [json!({"added":1})]);
            after[1].extend(b"deposit mina 1\n");
        }
        1 => fs::write(root.0.join("third"), []).unwrap(),
        _ => unreachable!(),
    }
    let result = child.wait_with_output().unwrap();
    assert_eq!(result.status.code(), Some(1));
    assert_eq!(result.stderr, format!("[-1,{code},{at}]\n").as_bytes());
    let mut received = first.to_vec();
    received.extend(result.stdout);
    let n = lines(&received).len();
    let block = kit.ids.len() + 2;
    assert!(n.is_multiple_of(block) && (block..256 * block).contains(&n));
    let mut request = Vec::new();
    let version = deals::hash(&seed[1]);
    for i in (0..n).step_by(block) {
        request.extend(metadata(
            &saved.args,
            i as u64 + 1,
            &version,
            kit,
            kit.ids.len(),
        ));
    }
    let prior = Root::new(seed);
    let raw = limited(market, &prior, 0, "mina", &rpc(request));
    assert_eq!(received, body(&raw));
    assert_eq!(root.read(), after);
    assert_eq!(&prior.read(), seed);
    writer(&root);
}
