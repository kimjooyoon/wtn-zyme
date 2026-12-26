fn buyers(market: &Market<'_>, seed: &Seed, cases: &Cases, base: Query<'_>, proof: &mut Witness) {
    let order = &market.lab.host["order"];
    let maker = order[2].as_u64().unwrap() as usize;
    let payload = &order[6];
    let text = payload.as_str().unwrap();
    for actor in cases.actors {
        for op in 0..=2 {
            for same in 0..=1 {
                let query = Query {
                    actor,
                    op,
                    same,
                    ..base
                };
                let rows = query.compare(market, seed, proof, false);
                assert_eq!(rows.len(), 1);
                let data = &rows[0]["structuredContent"];
                let entries = data["items"].as_array().unwrap();
                assert_eq!(entries.len(), base.ids.len());
                let mut first = None;
                for (i, payer) in cases.owners.iter().copied().enumerate() {
                    let answer = &entries[i];
                    if op == 1 {
                        assert_eq!(answer["phase"], "paid");
                        continue;
                    }
                    let item = if op == 0 { answer } else { &answer["text"] };
                    if actor == maker || actor == payer {
                        if let Some(origin) = first {
                            assert_eq!(item, &json!(origin));
                        } else {
                            first = Some(i);
                            assert_eq!(item, payload);
                        }
                    } else {
                        assert_eq!(item["withheld"], "not_paid");
                        assert_eq!(item["bytes"], text.len());
                        assert_eq!(item["sha256"], deals::hash(text.as_bytes()));
                        assert!(item["proof"].as_str().unwrap().starts_with("check-"));
                        assert!(!answer.to_string().contains(text));
                    }
                }
                assert_eq!(data.get("access").is_some(), actor != maker && op != 1);
                assert!(entries[5]["error"].is_string());
                if op == 0 {
                    assert!(entries[6]["error"].is_string() && entries[7]["error"].is_string());
                } else {
                    assert!(entries[6].get("if_paid").is_some());
                    assert_eq!(entries[7]["phase"], "given");
                    assert_eq!(entries[6]["text"], Value::Null);
                    assert_eq!(entries[7]["text"], Value::Null);
                }
            }
        }
    }
}

fn boundaries(
    market: &Market<'_>,
    seed: &Seed,
    cases: &Cases,
    base: Query<'_>,
    seen: &mut Witness,
) {
    let [other, mine, source] = [0, 1, 2].map(|i| base.ids[i]);
    for &budget in &cases.limits {
        let task = Query {
            ids: &[mine, source, mine, source],
            budget,
            ..base
        };
        let rows = task.compare(market, seed, seen, false);
        match budget {
            1..=11 => assert_eq!(rows[0]["isError"], true),
            12..=13 => {
                assert_eq!(rows.len(), 4);
                for row in &rows {
                    assert_eq!(
                        row["structuredContent"]["items"],
                        json!([market.lab.host["order"][6]])
                    );
                }
            }
            14..=15 => {
                assert_eq!(rows.len(), 2);
                for row in &rows {
                    assert_eq!(
                        row["structuredContent"]["items"],
                        json!([market.lab.host["order"][6], 0])
                    );
                }
                let cut = Query { pages: 1, ..task }.compare(market, seed, seen, false);
                assert_eq!(cut, rows[..1]);
                let suffix = Query {
                    pages: 1,
                    first: base.first + 1,
                    ids: &task.ids[2..],
                    ..task
                }
                .compare(market, seed, seen, false);
                assert_eq!(suffix, rows[1..]);
            }
            _ => assert_eq!(rows.len(), 1),
        }
        let view = Query {
            ids: &[mine, other, source],
            ..task
        }
        .compare(market, seed, seen, false);
        if budget == 12 {
            assert!(view[0]["structuredContent"]["access"].is_string());
            assert_eq!(view[0]["structuredContent"]["next_index"], 1);
            assert_eq!(view[1]["isError"], true);
        }
    }
    for op in [1, 2] {
        let trial = Query {
            op,
            ids: &[mine, source, mine],
            ..base
        };
        let full = trial.compare(market, seed, seen, false);
        let list = full[0]["structuredContent"]["items"].as_array().unwrap();
        for count in 1..=list.len() {
            let exact = serde_json::to_vec(&list[..count]).unwrap().len() as u32;
            for budget in [exact - 1, exact, exact + 1] {
                let pages = Query { budget, ..trial }.compare(market, seed, seen, false);
                let n = count - usize::from(budget < exact);
                if n == 0 {
                    assert_eq!(pages[0]["isError"], true);
                } else {
                    assert_eq!(
                        pages[0]["structuredContent"]["items"].as_array().unwrap(),
                        &list[..n]
                    );
                }
            }
        }
    }
}

fn originals(market: &Market<'_>, seed: &Seed, base: Query<'_>, cases: &Cases, seen: &mut Witness) {
    let current = &market.lab.host["order"];
    let maker = current[2].as_u64().unwrap() as usize;
    let text = &current[6];
    for actor in cases.actors {
        for op in [0, 2] {
            for same in [0, 1] {
                let output = Query {
                    actor,
                    op,
                    same,
                    ..base
                }
                .compare(market, seed, seen, false);
                let list = output[0]["structuredContent"]["items"].as_array().unwrap();
                let items = list
                    .iter()
                    .map(|row| if op == 0 { row } else { &row["text"] })
                    .collect::<Vec<_>>();
                if actor == maker {
                    assert_eq!(
                        json!(items),
                        if same == 0 {
                            json!([text, text, 1, 0, 1, 1])
                        } else {
                            json!([text, 0, 0, 0, 0, 0])
                        }
                    );
                } else {
                    let mut first = None;
                    for (item, payer) in items.iter().zip([2, 1, 1, 2, 1, 1]) {
                        if actor == payer {
                            let idx = if actor == 2 { 0 } else { 1 };
                            if first.is_none() {
                                assert_eq!(*item, text);
                                first = Some(idx);
                            } else {
                                assert_eq!(item.as_u64(), first);
                            }
                        } else {
                            assert_eq!(item["withheld"], "not_paid");
                            assert_eq!(item.get("proof").is_some(), payer == 2);
                        }
                    }
                }
            }
        }
    }
    let archive: Value = serde_json::from_slice(super::super::super::DATA).unwrap();
    let bytes: Vec<u8> = serde_json::from_value(archive["utf8"].clone()).unwrap();
    let dotted = archive["ids"][3].as_str().unwrap();
    let [a, b, c] = cases.ids.each_ref().map(String::as_str);
    let mut changed = bytes.clone();
    changed.push(b' ');
    let mut events = String::new();
    for (job, payload) in [(a, &bytes), (b, &bytes), (c, &changed), (dotted, &bytes)] {
        writeln!(
            events,
            "offer {job} {} {} {} sha256-{}",
            market.lab.actor(1),
            cases.payment,
            market.lab.actor(maker),
            deals::hash(payload)
        )
        .unwrap();
        writeln!(
            events,
            "prove {job} {} {}",
            market.lab.actor(maker),
            lines::to_hex(payload)
        )
        .unwrap();
    }
    let seeded = add(market, seed, &events);
    let ids = [a, b, c, dotted, a, b];
    let same = Query {
        ids: &ids,
        same: 1,
        actor: maker,
        ..base
    };
    let before = std::str::from_utf8(&bytes).unwrap();
    let after = std::str::from_utf8(&changed).unwrap();
    let plain = Query { same: 0, ..same }.compare(market, &seeded, seen, false);
    assert_eq!(
        plain[0]["structuredContent"]["items"],
        json!([before, before, after, before, 0, 1])
    );
    let grouped = same.compare(market, &seeded, seen, false);
    assert_eq!(
        grouped[0]["structuredContent"]["items"],
        json!([before, 0, after, 0, 0, 0])
    );
    let direct = Query {
        op: 2,
        actor: 1,
        ..same
    }
    .compare(market, &seeded, seen, false);
    assert_eq!(direct[0]["structuredContent"]["items"][3]["text"], 0);
    let locked = Query {
        op: 1,
        actor: 4,
        ..same
    }
    .compare(market, &seeded, seen, false);
    assert_eq!(locked[0]["structuredContent"]["items"][3]["claim"], dotted);
    let dir = Root::new(&seeded);
    let files = NAMES.map(|name| dir.0.join(name));
    let out = pinned(
        &dir,
        files.each_ref().map(|p| Some(p.as_path())),
        &market.lab.program,
        &["3", "4", "1"],
        &same.encode(&seeded),
    );
    assert_eq!(out.status.code(), Some(1));
    assert!(out.stdout.is_empty());
    assert_eq!(out.stderr, b"[-1,26,3]\n");
    assert_eq!(dir.read(), seeded);
}
