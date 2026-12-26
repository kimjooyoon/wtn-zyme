use super::*;

const CONFIG25: &[u8] = include_bytes!("../../../received.sequence.cases.json");
const RULE25: &[u8] = include_bytes!("../../../received.sequence.json");

fn paired(
    market: &Market<'_>,
    seed: &Seed,
    kit: &Kit,
    saved: &Approval,
    [delivered, accepted, mode, action, extra, reverse, start]: [u64; 7],
) -> (Value, usize) {
    let anchor = saved.anchor.as_ref().unwrap();
    let control = [extra.try_into().unwrap(), action.try_into().unwrap()];
    let mode = u8::try_from(mode).unwrap();
    let mut args = saved.args.clone();
    let mut order = Vec::new();
    if reverse == 1 {
        order.extend((0..kit.ids.len() as u8).rev());
        args["ids"].as_array_mut().unwrap().reverse();
    }
    let versions = pins(seed);
    let sequence = anchor
        .sequence(versions, start, mode, &order, control)
        .unwrap();
    let mut expanded = anchor.frame(versions, start, mode, &order).unwrap();
    let revision = deals::hash(&seed[1]);
    let mut plan = Vec::new();
    for step in 0..=extra {
        let first = start + plan.len() as u64;
        if step != 0 {
            expanded.extend(anchor.follow(versions, control[1], first, mode).unwrap());
        }
        if step != 0 && action == 0 {
            plan.push((first, "ledger_head", json!({"since":revision})));
        } else if mode == 0 {
            plan.push((first, "receipts", args.clone()));
        } else {
            let n = if mode == 1 {
                kit.ids.len()
            } else {
                delivered as usize
            };
            plan.extend(metadata(&args, first, &revision, kit, n));
        }
    }
    let calls = plan.len();
    let rpc = rpc(plan);
    let root = Root::new(seed);
    let oracle = limited(market, &root, 0, "mina", &rpc);
    let answer = body(&oracle);
    assert_eq!(&root.read(), seed);
    let rows = lines(answer);
    assert_eq!(rows.len(), calls);
    for (i, row) in rows.iter().enumerate() {
        assert_eq!(row["id"], start + i as u64);
    }
    let status = checked(rows[0].clone());
    assert_eq!(status["revision"], revision);
    assert_eq!(
        status["purchase"]["payment"],
        if accepted == 3 { "paid" } else { "not_paid" }
    );
    for (mode, input) in [("2", &expanded), ("3", &sequence)] {
        assert_eq!(
            held(&root, &market.lab.program, &["3", "2", mode], input),
            answer
        );
        assert_eq!(&root.read(), seed);
        writer(&root);
    }
    (identity(&rpc, &sequence, answer, seed), calls)
}

fn milestones(
    market: &Market<'_>,
    kit: &Kit,
    saved: &Approval,
    cases: &Cases,
    trials: &Value,
) -> (Seed, Vec<Value>, usize) {
    let wt = &market.pinned.as_ref().unwrap().0;
    let root = Root::new(&kit.seed);
    let mut deliveries = 0;
    let mut reviews = 0;
    let mut rows = Vec::new();
    let mut calls = 0;
    for trial in trials.as_array().unwrap() {
        let entry: [u64; 7] = serde_json::from_value(trial.clone()).unwrap();
        while deliveries < entry[0] as usize {
            let id = &kit.ids[deliveries];
            let text = &kit.samples[deliveries];
            let response =
                checked(root.mcp(wt, "--as", "mill", "give", json!({"id":id,"text":text})));
            assert!(response["receipt"].is_string());
            deliveries += 1;
        }
        while reviews < entry[1] as usize {
            root.add(
                wt,
                &format!("accept {} mina", kit.ids[cases.judged[reviews]]),
            );
            reviews += 1;
        }
        assert_eq!([deliveries as u64, reviews as u64], [entry[0], entry[1]]);
        let (pair, n) = paired(market, &root.read(), kit, saved, entry);
        rows.push(pair);
        calls += n;
    }
    assert_eq!(deliveries, kit.ids.len());
    assert_eq!(reviews, cases.judged.len());
    (root.read(), rows, calls)
}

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

fn approved(
    market: &Market<'_>,
    seed: &Seed,
    kit: &Kit,
    saved: &Approval,
    source: &str,
    scenario: &Value,
    stats: &Value,
) {
    use wtn_zyme::checks::purchase::{Approval as Grant, execute};

    let [orders, steps, action]: [u64; 3] = serde_json::from_value(scenario.clone()).unwrap();
    let anchor = saved.anchor.as_ref().unwrap();
    let opening = anchor.frame(pins(seed), 1, 2, &[]).unwrap();
    let revision = deals::hash(&seed[1]);
    let mut original = Vec::new();
    for n in 0..steps {
        let first = original.len() as u64 + 1;
        if n == 0 || action == 1 {
            original.extend(metadata(
                &saved.args,
                first,
                &revision,
                kit,
                orders as usize,
            ));
        } else {
            original.push((first, "ledger_head", json!({"since":revision})));
        }
    }
    let bytes = rpc(original);
    assert_eq!(deals::hash(&bytes), stats["pair"][0]);
    let grant = Grant {
        wtn: source,
        buyer: 2,
        steps,
        action,
        opening: &opening,
    };
    let root = Root::new(seed);
    let mut calls = 0;
    let answer = execute(520, &grant, &bytes, |argv, wire| {
        calls += 1;
        assert_eq!(deals::hash(wire), stats["pair"][1]);
        let argv = argv.map(|k| k.to_string());
        Ok(held(
            &root,
            &market.lab.program,
            &argv.each_ref().map(String::as_str),
            wire,
        ))
    })
    .unwrap();
    assert_eq!(calls, action);
    if action == 1 {
        assert_eq!(deals::hash(&answer.unwrap()), stats["pair"][2]);
        assert_eq!(
            execute(520, &grant, &bytes, |_, _| Ok(Vec::new())),
            Err((31, 3))
        );
        assert_eq!(
            execute(520, &grant, &bytes, |_, _| Err((21, 0))),
            Err((21, 0))
        );
    } else {
        assert!(answer.is_none());
    }
    assert_eq!(execute(521, &grant, &bytes, |_, _| panic!()), Ok(None));
    assert!(execute(520, &grant, &bytes[1..], |_, _| panic!()).is_err());
    if action == 1 {
        let mut altered = opening.clone();
        for i in 0..altered.len() {
            altered[i] ^= 1;
            let invalid = Grant {
                opening: &altered,
                ..grant
            };
            assert!(execute(520, &invalid, &bytes, |_, _| panic!()).is_err());
            altered[i] ^= 1;
        }
        for invalid in [
            Grant {
                wtn: "0000000000000000000000000000000000000000",
                ..grant
            },
            Grant {
                buyer: grant.buyer + 1,
                ..grant
            },
            Grant {
                steps: grant.steps - 1,
                ..grant
            },
            Grant { action: 0, ..grant },
        ] {
            assert!(execute(520, &invalid, &bytes, |_, _| panic!()).is_err());
        }
    }
    assert_eq!(&root.read(), seed);
    writer(&root);
    eprintln!(
        "{}",
        json!([62, 8, 520, action, steps, calls, stats["size"][4]])
    );
}

pub(crate) fn verify(market: &Market<'_>) -> Value {
    let cfg: Value = serde_json::from_slice(CONFIG25).unwrap();
    let base: Value = serde_json::from_slice(CONFIG).unwrap();
    let prior: Value = serde_json::from_slice(SETUP).unwrap();
    let cases: Cases = serde_json::from_slice(CASES).unwrap();
    assert_eq!(prior["control"]["exe"], IDLE);
    for key in [
        "bench", "raw", "clock", "samples", "sides", "size", "units", "pair",
    ] {
        assert_eq!(cfg[key], prior[key]);
    }
    let mut saved = Approval::default();
    let kit = cases.purchase(market, Some(&mut saved));
    let (seed, pairs, calls) = milestones(market, &kit, &saved, &cases, &cfg["cases"]);
    let faults = denial(market, &seed, &kit, &saved);
    let concurrent: Vec<[u8; 3]> = serde_json::from_value(cfg["concurrent"].clone()).unwrap();
    for &trial in &concurrent {
        interrupted(market, &seed, &kit, &saved, trial);
    }
    let mut comparisons = Vec::new();
    let mut metrics = Vec::new();
    for (i, scenario) in cfg["bench"].as_array().unwrap().iter().enumerate() {
        let (pair, stats) = repeat(market, &seed, &kit, &saved, scenario, true);
        approved(
            market,
            &seed,
            &kit,
            &saved,
            base["source"].as_str().unwrap(),
            scenario,
            &stats,
        );
        assert_eq!(stats["raw"], cfg["raw"][i]);
        assert_eq!(stats["size"][1], 1);
        if i == 0 {
            assert_eq!(stats["met"][2], true);
            assert_eq!(stats["met"][3], true);
        }
        comparisons.push(pair);
        metrics.push(stats);
    }
    let checks = json!({"calls":calls,"frames":pairs.len(),"faults":faults+concurrent.len(),
        "sha256":deals::hash(&serde_json::to_vec(&pairs).unwrap()),
        "series":deals::hash(&serde_json::to_vec(&comparisons).unwrap())});
    assert_eq!(checks, cfg["expected"]);
    assert_eq!(json!(pairs), cfg["pairs"]);
    json!({"checks":checks,"metrics":metrics,"source":base["source"],"policy":deals::hash(RULE25)})
}
