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

include!("sequence_check/denial.rs");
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
