struct Buyer<'a> {
    root: Root,
    oracle: Peer,
    agent: Peer,
    anchor: &'a Anchor,
    args: Value,
    kit: &'a Kit,
    first: u64,
    seen: Seed,
    pairs: Vec<Value>,
}

impl<'a> Buyer<'a> {
    fn open(market: &Market<'_>, kit: &'a Kit, saved: &'a Approval) -> Self {
        let root = Root::new(&kit.seed);
        let wt = &market.pinned.as_ref().unwrap().0;
        let mut oracle = Peer::open(
            &root,
            wt,
            &[
                ".",
                "mcp",
                "--market-fds",
                "8",
                "9",
                "--ledger-buyer",
                "mina",
                "0",
            ],
        );
        let hello = oracle.exchange(&header(), 1);
        assert_eq!(body(&hello), b"");
        let agent = Peer::open(&root, &market.lab.program, &["3", "2", "2"]);
        let mut args = saved.args.clone();
        args["ids"].as_array_mut().unwrap().reverse();
        Self {
            root,
            oracle,
            agent,
            args,
            first: 1,
            anchor: saved.anchor.as_ref().unwrap(),
            kit,
            seen: kit.seed.clone(),
            pairs: vec![],
        }
    }

    fn step(&mut self, action: Option<u8>, count: usize, settled: bool) {
        let seed = self.root.read();
        let changed = seed[1] != self.seen[1];
        let poll = action == Some(0);
        assert!(!changed || poll);
        assert_eq!(self.seen[0], seed[0]);
        assert!(seed[1].starts_with(&self.seen[1]));
        let first = self.first;
        let revision = deals::hash(&seed[1]);
        let mut plan = Vec::new();
        if poll {
            plan.push((
                first,
                "ledger_head",
                json!({"since":deals::hash(&self.seen[1])}),
            ));
        }
        if !poll || changed {
            plan.extend(metadata(
                &self.args,
                first + u64::from(poll),
                &revision,
                self.kit,
                count,
            ));
        }
        let n = plan.len();
        let raw = rpc(plan);
        let wtn = raw.strip_prefix(header().as_slice()).unwrap();
        let frame = if let Some(op) = action {
            self.anchor.follow(pins(&self.seen), op, first, 2).unwrap()
        } else {
            let order = (0..self.kit.ids.len() as u8).rev().collect::<Vec<_>>();
            self.anchor
                .frame(pins(&self.seen), first, 2, &order)
                .unwrap()
        };
        let expected = self.oracle.exchange(wtn, n);
        writer(&self.root);
        assert_eq!(self.root.read(), seed);
        let received = self.agent.exchange(&frame, n);
        writer(&self.root);
        assert_eq!(self.root.read(), seed);
        assert_eq!(received, expected);
        let mut records = lines(&received).into_iter();
        if poll {
            let result = checked(records.next().unwrap());
            if changed {
                assert_eq!(
                    result,
                    json!({"unchanged":false,"day":0,"revision":revision})
                );
            } else {
                assert_eq!(result, json!({"unchanged":true}));
            }
        }
        if changed || !poll {
            let page = checked(records.next().unwrap());
            assert_eq!(page["revision"], revision);
            assert_eq!(
                page["purchase"]["payment"],
                if settled { "paid" } else { "not_paid" }
            );
            assert_eq!(page["purchase"]["retry_payment"], false);
            for (i, &k) in self.kit.order.iter().rev().enumerate() {
                let slot = &page["positions"][i];
                if k >= count {
                    assert_eq!(slot, "offered");
                } else if settled {
                    assert!(slot.is_number());
                }
            }
            for &k in &self.kit.order {
                if k < count {
                    assert_eq!(
                        checked(records.next().unwrap())["value"],
                        self.kit.samples[k]
                    );
                }
            }
            assert_eq!(checked(records.next().unwrap()), json!({"unchanged":true}));
        }
        assert!(records.next().is_none());
        self.pairs.push(identity(wtn, &frame, &expected, &seed));
        self.first += n as u64;
        self.seen = seed;
    }
}

fn lifecycle(
    market: &Market<'_>,
    kit: &Kit,
    saved: &Approval,
    cases: &Cases,
) -> (Seed, Vec<Value>, u64) {
    let wt = &market.pinned.as_ref().unwrap().0;
    let mut live = Buyer::open(market, kit, saved);
    live.step(None, 0, false);
    live.step(Some(0), 0, false);
    for (i, (id, text)) in kit.ids.iter().zip(&kit.samples).enumerate() {
        let outcome =
            checked(
                live.root
                    .mcp(wt, "--as", "mill", "give", json!({"id":id,"text":text})),
            );
        assert!(outcome["receipt"].is_string());
        if [2, 5, kit.ids.len()].contains(&(i + 1)) {
            live.step(Some(0), i + 1, false);
            live.step(Some(1), i + 1, false);
        }
    }
    for &index in &cases.judged {
        live.root
            .add(wt, &format!("accept {} mina", kit.ids[index]));
    }
    let n = kit.ids.len();
    live.step(Some(0), n, true);
    live.step(Some(0), n, true);
    live.step(Some(1), n, true);
    live.agent.end(None);
    live.oracle.end(None);
    assert_eq!(live.root.read(), live.seen);
    writer(&live.root);
    (live.seen, live.pairs, live.first - 1)
}

fn refusal(market: &Market<'_>, seed: &Seed, anchor: &Anchor) -> usize {
    let open = anchor.frame(pins(seed), 1, 0, &[]).unwrap();
    let next = anchor.follow(pins(seed), 0, 2, 0).unwrap();
    let mut count = 0;
    let mut deny = |mut frame: Vec<u8>, change: u8, fault: (u32, usize)| {
        let root = Root::new(seed);
        let mut session = Peer::open(&root, &market.lab.program, &["3", "2", "2"]);
        let row = checked(lines(&session.exchange(&open, 1)).remove(0));
        assert_eq!(row["purchase"]["payment"], "paid");
        writer(&root);
        match change {
            0 => (),
            1 => {
                let mut drift = seed[1].clone();
                drift[0] = b'x';
                fs::write(root.0.join(NAMES[1]), drift).unwrap();
            }
            2 => fs::write(root.0.join(NAMES[1]), &seed[1][..3]).unwrap(),
            3 => fs::write(root.0.join(NAMES[0]), &b" "[..]).unwrap(),
            4 => {
                let path = root.0.join(NAMES[1]);
                fs::remove_file(&path).unwrap();
                fs::OpenOptions::new()
                    .mode(0o600)
                    .create_new(true)
                    .write(true)
                    .open(path)
                    .unwrap()
                    .write_all(&seed[1])
                    .unwrap();
            }
            5 => {
                root.add(&market.pinned.as_ref().unwrap().0, "deposit mina 1");
                frame[110] = 1;
            }
            _ => unreachable!(),
        }
        let before = root.read();
        session.send(&frame);
        session.end(Some(fault));
        assert_eq!(root.read(), before);
        writer(&root);
        count += 1;
    };
    for (pos, err) in [
        (12, (31, 2)),
        (44, (31, 0)),
        (76, (31, 1)),
        (108, (27, 0)),
        (110, (26, 0)),
        (119, (26, 0)),
        (120, (31, 5)),
    ] {
        let mut broken = next.clone();
        broken[pos] ^= 8;
        deny(broken, 0, err);
    }
    for cut in [1, 3, 4, 10, 151] {
        deny(next[..cut].to_vec(), 0, (27, 0));
    }
    deny(65533u32.to_le_bytes().to_vec(), 0, (4, 0));
    deny(open.clone(), 0, (27, 0));
    for (change, err) in [
        (1, (31, 1)),
        (2, (31, 1)),
        (3, (31, 0)),
        (4, (31, 3)),
        (5, (31, 1)),
    ] {
        deny(next.clone(), change, err);
    }
    let root = Root::new(seed);
    let mut wrong = Peer::open(&root, &market.lab.program, &["3", "4", "2"]);
    let first = checked(lines(&wrong.exchange(&open, 1)).remove(0));
    assert_eq!(first["purchase"]["reason"], "wrong_terms");
    assert_eq!(first["purchase"]["payment"], "unknown");
    wrong.send(&next);
    wrong.end(Some((18, 0)));
    let mut overflow = Peer::open(&root, &market.lab.program, &["3", "2", "2"]);
    assert_eq!(lines(&overflow.exchange(&open, 1)).len(), 1);
    let expected = overflow.exchange(&next, 1);
    for _ in 2..256 {
        assert_eq!(overflow.exchange(&next, 1), expected);
    }
    overflow.send(&next);
    overflow.end(Some((4, 256)));
    writer(&root);
    assert_eq!(root.read(), *seed);
    count + 2
}
