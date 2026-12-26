#[derive(Default)]
struct Proof {
    pairs: Vec<Value>,
    metrics: Vec<Value>,
    outcomes: [usize; 3],
    calls: usize,
    frames: usize,
}

struct Trial<'a> {
    seed: &'a Seed,
    query: Request<'a>,
    stored: Option<(&'a Approved, &'a [u8])>,
    expect: &'a str,
    extra: u8,
}

impl Trial<'_> {
    fn compare(&self, market: &Market<'_>, proof: &mut Proof) -> Value {
        let q = self.query;
        let who = market.lab.actor(q.actor);
        let role = q.actor.to_string();
        let reader = Root::new(self.seed);
        let page = single(market, &reader, 0, who, "receipts", q.args.clone());
        guard(&reader, self.seed);
        let ids = q.args["ids"].as_array().unwrap();
        let positions = page["positions"].as_array().unwrap();
        assert_eq!(positions.len(), ids.len());
        assert_eq!(page["revision"], deals::hash(&self.seed[1]));
        let verdict = match self.expect {
            "paid" => 0,
            "not_paid" => 1,
            _ => 2,
        };
        let mut binding = json!({"v":2,"payment":(["paid","not_paid","unknown"][verdict]),"retry_payment":false,
            "content":"unchecked","submission":"unproven","funding":"unverified","orders":ids.len(),"quote_id":q.args["purchase"]["quote_id"]});
        if verdict == 2 {
            binding["reason"] = self.expect.into();
        }
        assert_eq!(page["purchase"], binding);
        proof.outcomes[verdict] += 1;
        let mut reads = Vec::new();
        if verdict != 2 && q.mode != 0 {
            for row in q.args["purchase"]["offers"].as_array().unwrap() {
                let text = row.as_str().unwrap();
                if text.starts_with('#') {
                    continue;
                }
                let id = text.split(' ').nth(1).unwrap();
                let slot = ids.iter().position(|key| key == id).unwrap();
                if q.mode == 2 && matches!(positions[slot].as_str(), Some("offered" | "cancelled"))
                {
                    continue;
                }
                reads.push((id, positions[slot].is_number()));
            }
        }
        let mut plan = Vec::new();
        for _ in 0..=self.extra {
            plan.push((q.first + plan.len() as u64, "receipts", q.args.clone()));
            for (id, _) in &reads {
                plan.push((q.first + plan.len() as u64, "read", json!({"id":id})));
            }
            if q.mode != 0 && verdict != 2 {
                plan.push((
                    q.first + plan.len() as u64,
                    "ledger_head",
                    json!({"since":page["revision"]}),
                ));
            }
        }
        let count = plan.len();
        let rpc = rpc(plan);
        let public = Root::new(self.seed);
        let oracle = limited(market, &public, 0, who, &rpc);
        let expected = body(&oracle);
        guard(&public, self.seed);
        let rows = lines(expected);
        assert_eq!(rows.len(), count);
        for (i, row) in rows.iter().enumerate() {
            assert_eq!(row["id"], q.first + i as u64);
        }
        let mut rows = rows.into_iter();
        for _ in 0..=self.extra {
            assert_eq!(checked(rows.next().unwrap()), page);
            for (id, paid) in &reads {
                let row = rows.next().unwrap();
                if *paid {
                    assert_eq!(checked(row)["value"], id.split_once('.').unwrap().1);
                } else {
                    rejected(&row);
                }
            }
            if q.mode != 0 && verdict != 2 {
                assert_eq!(checked(rows.next().unwrap()), json!({"unchanged":true}));
            }
        }
        assert!(rows.next().is_none());
        let explicit = full(q, &market.lab.host, self.seed, self.extra);
        let compact = self.stored.map(|(saved, order)| {
            saved
                .frame(pins(self.seed), q.first, q.mode, order, self.extra)
                .unwrap()
        });
        let channel = ["3", role.as_str(), "1"];
        for wire in std::iter::once(&explicit).chain(compact.iter()) {
            let root = Root::new(self.seed);
            let result = held(&root, &market.lab.program, &channel, wire);
            guard(&root, self.seed);
            assert_eq!(result.len(), expected.len());
            assert_eq!(result, expected);
            proof.frames += 1;
        }
        let wire = compact.as_ref().unwrap_or(&explicit);
        let pair = identity(&rpc, wire, expected, self.seed);
        let size = [
            count,
            1,
            rpc.len() - header().len(),
            wire.len(),
            expected.len(),
        ];
        proof.pairs.push(json!([
            pair,
            size,
            deals::hash(&oracle),
            deals::hash(&explicit)
        ]));
        proof.calls += count;
        if self.extra > 0 {
            let setups = [
                (
                    market.pinned.as_ref().unwrap().0.as_path(),
                    &[
                        ".",
                        "mcp",
                        "--market-fds",
                        "8",
                        "9",
                        "--ledger-buyer",
                        who,
                        "0",
                    ][..],
                    rpc.as_slice(),
                ),
                (
                    market.lab.program.as_path(),
                    channel.as_slice(),
                    wire.as_slice(),
                ),
            ];
            let cost_check::Series {
                medians: [ns, rss],
                samples,
                idle,
            } = cost_check::series(
                market,
                self.seed,
                setups,
                expected,
                Some((&oracle, Path::new(IDLE))),
            );
            let resolved = above_idle(&samples[1], &idle);
            let [speed, memory, rate]: [u64; 3] =
                serde_json::from_value(market.lab.cases["clock"]["goal"].clone()).unwrap();
            let met = [
                ns[0] / ns[1] >= speed,
                resolved && rss[0] / rss[1] >= memory,
                size[0] / size[1] >= rate as usize,
                size[2] / size[3] >= rate as usize,
            ];
            proof.metrics.push(json!({"ns":ns,"rss":rss,"samples":samples,"idle":idle,"above_idle":resolved,"size":size,
                "full":explicit.len(),"met":met,"pair":pair,"raw":deals::hash(&oracle)}));
        }
        page
    }
}

fn legacy(args: &Value) -> Value {
    let records: Value =
        serde_json::from_slice(include_bytes!("../../../../received.direct.json")).unwrap();
    let mut before = args.clone();
    assert!(!records["ids"][0].as_str().unwrap().is_ascii());
    before["ids"][0] = records["ids"][0].clone();
    before
}

fn faults(market: &Market<'_>, order: &Purchase, saved: &Approved, buyer: usize) -> usize {
    let mut rejected = 0;
    let root = Root::new(&order.paid);
    let role = buyer.to_string();
    let names = NAMES.map(|name| root.0.join(name));
    let files = names.each_ref().map(|p| Some(p.as_path()));
    let mut reject = |wire: &[u8], code: u32, at: usize| {
        let out = pinned(&root, files, &market.lab.program, &["3", &role, "1"], wire);
        assert_eq!(out.status.code(), Some(1));
        assert_eq!(out.stderr, format!("[-1,{code},{at}]\n").as_bytes());
        assert!(out.stdout.is_empty());
        guard(&root, &order.paid);
        rejected += 1;
    };
    let versions = pins(&order.paid);
    let wire = saved.frame(versions, 1, 2, &[], 15).unwrap();
    for (i, code, at) in [
        (0, 27, 0),
        (12, 31, 2),
        (44, 31, 0),
        (76, 31, 1),
        (112, 31, 5),
        (153, 31, 5),
    ] {
        let mut bad = wire.clone();
        bad[i] ^= 1;
        reject(&bad, code, at);
    }
    for offset in [1, 4, 109, 111, 143, wire.len() - 1] {
        reject(&wire[..offset], 27, 0);
    }
    let mut bad = wire.clone();
    bad[111] = 2;
    reject(&bad, 26, 0);
    bad[44] ^= 1;
    reject(&bad, 26, 0);
    let mut bad = wire.clone();
    bad[44] ^= 1;
    bad[76] ^= 1;
    reject(&bad, 31, 0);
    let old = legacy(&order.args);
    let q = Request {
        actor: buyer,
        first: 1,
        mode: 0,
        args: &old,
    };
    let mut missing = full(q, &market.lab.host, &order.paid, 0);
    reject(&missing, 26, 0);
    assert_ne!(missing[147] & 0x80, 0);
    missing[147] ^= 0x80;
    reject(&missing, 26, 0);
    let mut tagged = full(
        Request {
            args: &order.args,
            ..q
        },
        &market.lab.host,
        &order.paid,
        0,
    );
    tagged[147] |= 0x80;
    reject(&tagged, 26, 0);
    let mut changed = order.args.clone();
    changed["purchase"]["approval"] = "0".repeat(64).into();
    let q = Request {
        actor: buyer,
        first: 1,
        mode: 2,
        args: &changed,
    };
    reject(&full(q, &market.lab.host, &order.paid, 1), 18, 0);
    let n = order.args["ids"].as_array().unwrap().len() as u64;
    reject(
        &saved.frame(versions, (1 << 53) - n - 2, 2, &[], 1).unwrap(),
        26,
        0,
    );
    reject(&saved.frame(versions, 1, 2, &[], 255).unwrap(), 4, 0);
    let valid = order.args["purchase"]["approval"].as_str().unwrap();
    for value in [
        json!(null),
        json!(1),
        json!("a".repeat(63)),
        json!("a".repeat(65)),
        json!("A".repeat(64)),
        json!(format!("{}\u{03b1}", &valid[0..62])),
    ] {
        let mut copy = order.args.clone();
        copy["purchase"]["approval"] = value;
        assert!(Approved::save(&copy).is_err());
    }
    rejected
}
