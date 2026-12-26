fn phases(page: &Value, args: &Value, order: &[Value]) -> Vec<Value> {
    let ids = args["ids"].as_array().unwrap();
    order
        .iter()
        .map(|name| {
            let slot = &page["positions"][ids.iter().position(|k| k == name).unwrap()];
            if let Some(k) = slot.as_u64() {
                page["rows"][k as usize].clone()
            } else {
                slot.clone()
            }
        })
        .collect()
}

fn scenarios(
    market: &Market<'_>,
    cases: &Cases,
    kit: &Kit,
    base: Request<'_>,
    proof: &mut Evidence,
) -> (Seed, Value) {
    let ids = base.args["ids"].as_array().unwrap();
    assert_eq!(
        ids,
        &kit.order
            .iter()
            .map(|&i| json!(kit.ids[i]))
            .collect::<Vec<_>>()
    );
    let mut totals = [0usize; 4];
    let mut sizes = [[0usize; 5]; 3];
    let mut finished = None;
    for (tag, count, target) in &cases.states {
        let seed = kit.fill(market, cases, tag, *count);
        let verdict = if tag == "done" { "paid" } else { "not_paid" };
        let mut reference = None;
        for order in 0..3 {
            let mut args = base.args.clone();
            let keys = args["ids"].as_array_mut().unwrap();
            match order {
                1 => keys.reverse(),
                2 => keys.rotate_left(8),
                _ => (),
            }
            let mut paired = None;
            for mode in 0..=2 {
                let query = Request {
                    args: &args,
                    mode,
                    ..base
                };
                let sample = query.compare(
                    market,
                    &seed,
                    verdict,
                    proof,
                    order == 0 && mode == 2 && matches!(tag.as_str(), "mixed" | "done"),
                );
                let fixed = phases(&sample.page, &args, ids);
                if let Some(prev) = &reference {
                    assert_eq!(prev, &fixed);
                } else {
                    reference = Some(fixed.clone());
                }
                if order == 0 {
                    for (n, value) in sizes[mode as usize].iter_mut().zip(sample.size) {
                        *n += value;
                    }
                }
                if mode == 0 {
                    assert!(sample.results.is_empty());
                    continue;
                }
                let mut list = sample.results.iter();
                let mut found = Vec::new();
                for (i, phase) in fixed.iter().enumerate() {
                    if mode == 2 && matches!(phase.as_str(), Some("offered" | "cancelled")) {
                        found.push(None);
                        continue;
                    }
                    let row = list.next().unwrap();
                    let result = &row["result"];
                    if result["isError"] == true {
                        assert!(
                            result["content"][0]["text"]
                                .as_str()
                                .unwrap()
                                .contains(ids[i].as_str().unwrap())
                        );
                        found.push(None);
                    } else {
                        found.push(Some(
                            result["structuredContent"]["value"]
                                .as_str()
                                .unwrap()
                                .to_string(),
                        ));
                    }
                }
                assert!(list.next().is_none());
                let mut original = sample.page;
                if order != 0 {
                    original["positions"] = ids
                        .iter()
                        .map(|id| {
                            let j = args["ids"]
                                .as_array()
                                .unwrap()
                                .iter()
                                .position(|x| x == id)
                                .unwrap();
                            original["positions"][j].clone()
                        })
                        .collect();
                }
                let values = reconcile(kit, &original, &found, tag, *count);
                assert_eq!(&values, target);
                if mode == 1 {
                    paired = Some(found);
                } else {
                    assert_eq!(paired.as_ref(), Some(&found));
                    if order == 0 {
                        for (sum, n) in totals.iter_mut().zip(values) {
                            *sum += n;
                        }
                    }
                }
            }
        }
        if tag == "done" {
            finished = Some(seed);
        }
    }
    (finished.unwrap(), json!({"sizes":sizes,"totals":totals}))
}

fn digest(args: &mut Value) {
    let p = &mut args["purchase"];
    let list = p["offers"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s.as_str().unwrap())
        .collect::<Vec<_>>();
    let bytes = format!("wtn quote v2\n{}\n{}", p["free"], list.join("\n"));
    p["quote_id"] = deals::hash(bytes.as_bytes()).into();
}

fn mutations(market: &Market<'_>, finished: &Seed, base: Request<'_>, proof: &mut Evidence) {
    let mut trial = |mut args: Value, rehash: bool, expected: &str| {
        if rehash {
            digest(&mut args);
        }
        let query = Request {
            args: &args,
            mode: 2,
            ..base
        };
        let reply = query.compare(market, finished, expected, proof, false);
        if !matches!(expected, "paid" | "not_paid") {
            assert!(reply.results.is_empty());
        }
    };
    for (i, reason) in [
        "incomplete_approval",
        "id_mismatch",
        "id_mismatch",
        "changed_terms",
        "changed_terms",
        "duplicate_approval",
        "changed_terms",
        "changed_terms",
        "incomplete_approval",
    ]
    .into_iter()
    .enumerate()
    {
        let mut args = base.args.clone();
        match i {
            0 => {
                args["ids"].as_array_mut().unwrap().pop();
            }
            1 => args["ids"][16] = args["ids"][0].clone(),
            2 => args["ids"][16] = "elsewhere".into(),
            3 => args["purchase"]["free"] = 1.into(),
            4 => args["purchase"]["quote_id"] = "0".repeat(64).into(),
            5 => args["purchase"]["offers"][16] = args["purchase"]["offers"][0].clone(),
            6 => args["purchase"]["offers"].as_array_mut().unwrap().reverse(),
            7 => args["purchase"]["offers"]
                .as_array_mut()
                .unwrap()
                .push("#skip".into()),
            8 => {
                args["purchase"]["offers"].as_array_mut().unwrap().pop();
            }
            _ => unreachable!(),
        }
        trial(args, false, reason);
    }
    for (row, reason) in [
        ("x", "invalid_terms"),
        ("offer kit.p16 mina 4", "invalid_terms"),
        ("offer kit.p16 lee 4 mill", "wrong_terms"),
        ("offer kit.p16 mina 4 mill p extra", "wrong_terms"),
        ("offer kit.p16 mina 4 ", "wrong_terms"),
        ("offer kit.p16 mina nope mill", "invalid_amount"),
        (
            "offer kit.p16 mina 18446744073709551616 mill",
            "invalid_amount",
        ),
        ("offer kit.p16 mina 5 mill", "order_mismatch"),
        ("offer kit.p16 mina 4 lee", "delivery_mismatch"),
        ("offer kit.p16 mina 4 mill", "delivery_mismatch"),
    ] {
        let mut args = base.args.clone();
        args["purchase"]["offers"][0] = row.into();
        trial(args, true, reason);
    }
    let mut joined = base.args.clone();
    joined["purchase"]["offers"][0] = "offer kit.p16 mina 5 mill".into();
    joined["ids"][16] = "elsewhere".into();
    trial(joined.clone(), true, "order_mismatch");
    joined["ids"].as_array_mut().unwrap().reverse();
    trial(joined, true, "id_mismatch");
    let mut before = base.args.clone();
    before["purchase"]["offers"][0] = "offer kit.p16 mina 5 mill".into();
    trial(before, false, "changed_terms");
    let mut comment = base.args.clone();
    comment["purchase"]["offers"]
        .as_array_mut()
        .unwrap()
        .insert(0, "#skip".into());
    trial(comment, true, "paid");
    let mut adjusted = base.args.clone();
    for line in adjusted["purchase"]["offers"].as_array_mut().unwrap() {
        *line = line.as_str().unwrap().replace(" mina ", " lee ").into();
    }
    digest(&mut adjusted);
    for (args, reason) in [(base.args, "wrong_terms"), (&adjusted, "order_mismatch")] {
        Request {
            actor: 4,
            args,
            ..base
        }
        .compare(market, finished, reason, proof, false);
    }
}

pub(crate) fn verify(market: &Market<'_>) -> Value {
    let spec: Value = serde_json::from_slice(CONFIG).unwrap();
    let cases: Cases = serde_json::from_slice(CASES).unwrap();
    let mut approved = Approval::default();
    let kit = cases.purchase(market, Some(&mut approved));
    let base = Request {
        actor: cases.roles[1],
        mode: 2,
        first: 1,
        args: &approved.args,
    };
    let mut proof = Evidence::default();
    let missing = base.compare(
        market,
        &approved.seed,
        "order_unconfirmed",
        &mut proof,
        false,
    );
    assert!(missing.results.is_empty());
    let (finished, states) = scenarios(market, &cases, &kit, base, &mut proof);
    mutations(market, &finished, base, &mut proof);
    skipped(market, &mut proof);
    let faults = guards(market, &finished, &kit.seed, base, &mut proof);
    let controls = peers(market, &finished, base);
    let checks = json!({"faults":faults,"controls":controls,"states":states,"groups":proof.groups.len(),"bytes":proof.bytes,
        "compact":proof.variants,"outcomes":proof.outcomes,"reasons":proof.reasons,
        "sha256":deals::hash(&serde_json::to_vec(&proof.groups).unwrap())});
    assert_eq!(checks, spec["expected"]);
    json!({"checks":checks,"metrics":proof.metrics,"policy":deals::hash(POLICY),"source":spec["source"]})
}
