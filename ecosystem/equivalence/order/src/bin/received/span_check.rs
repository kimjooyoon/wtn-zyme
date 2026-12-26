use super::*;
use anchor::Anchor;

const CASES23: &[u8] = include_bytes!("../../../received.span.cases.json");

#[derive(Default)]
struct Checks {
    runs: Evidence,
    groups: Vec<Value>,
    totals: [usize; 6],
    metrics: Vec<Value>,
}

fn pins(seed: &Seed) -> [[u8; 32]; 2] {
    seed.each_ref().map(|bytes| hash(bytes))
}

fn packet(data: &[u8]) -> Vec<u8> {
    let mut wire = wrap(data);
    wire[6] = 23;
    wire
}

impl Checks {
    fn compare(
        &mut self,
        market: &Market<'_>,
        seed: &Seed,
        anchor: &Anchor,
        request: Request<'_>,
        options: (&[u8], &str, bool),
    ) -> Sample {
        let (slots, verdict, measure) = options;
        let reference = request.compare(market, seed, verdict, &mut self.runs, false);
        let expected = body(&reference.response);
        let wire = anchor
            .frame(pins(seed), request.first, request.mode, slots)
            .unwrap();
        let root = Root::new(seed);
        let output = held(
            &root,
            &market.lab.program,
            &["3", &request.actor.to_string(), "1"],
            &wire,
        );
        assert_eq!(root.read(), *seed);
        assert_eq!(output, expected);
        let [calls, frames, rpc, full, reply] = reference.size;
        let size = [calls, frames, rpc, wire.len(), reply];
        for (total, item) in
            self.totals
                .iter_mut()
                .zip([calls, frames, rpc, wire.len(), reply, full])
        {
            *total += item;
        }
        self.groups
            .push(json!([deals::hash(&wire), deals::hash(expected), size]));
        if measure {
            let [ns, rss] = cost_check::measure_channel(
                market,
                seed,
                request.actor,
                &reference.request,
                &wire,
                expected,
                true,
            );
            let [speed, memory, rate]: [u64; 3] =
                serde_json::from_value(market.lab.cases["clock"]["goal"].clone()).unwrap();
            let met = [
                ns[0] / ns[1] >= speed,
                rss[0] / rss[1] >= memory,
                calls as u64 >= rate,
                rpc / wire.len() >= rate as usize,
            ];
            self.metrics
                .push(json!({"size":size,"full":full,"ns":ns,"rss":rss,"met":met}));
        }
        reference
    }

    fn paid(&mut self, market: &Market<'_>, cases: &Cases, large: bool) -> usize {
        let mut saved = Approval::default();
        let kit = cases.purchase(market, Some(&mut saved));
        let anchor = saved.anchor.as_ref().unwrap();
        let n = kit.ids.len();
        assert_eq!(
            saved.args["ids"],
            json!(kit.order.iter().map(|&k| &kit.ids[k]).collect::<Vec<_>>())
        );
        let mut faults = 0;
        for (state, count) in [("empty", 0), ("mixed", 5), ("done", n)] {
            if large && state == "mixed" {
                continue;
            }
            let seed = kit.fill(market, cases, state, count);
            let paid = state == "done";
            let mut ordered = None;
            let mut expected_phases = None;
            for kind in 0..3 {
                let mut args = saved.args.clone();
                let mut slots: Vec<u8> = (0..n as u8).collect();
                match kind {
                    1 => slots.reverse(),
                    2 => slots.rotate_left(8),
                    _ => (),
                }
                args["ids"] = Value::Array(
                    slots
                        .iter()
                        .map(|&id| saved.args["ids"][id as usize].clone())
                        .collect(),
                );
                if kind == 0 {
                    slots.clear();
                }
                for mode in 0..3 {
                    if large && !paid && mode == 1 {
                        continue;
                    }
                    let req = Request {
                        args: &args,
                        mode,
                        actor: cases.roles[1],
                        first: 1,
                    };
                    let bench = kind == 0 && mode == 2 && state != "empty";
                    let check = self.compare(
                        market,
                        &seed,
                        anchor,
                        req,
                        (&slots, if paid { "paid" } else { "not_paid" }, bench),
                    );
                    let normalized =
                        phases(&check.page, &args, saved.args["ids"].as_array().unwrap());
                    assert_eq!(
                        expected_phases.get_or_insert_with(|| normalized.clone()),
                        &normalized
                    );
                    if mode == 0 {
                        assert!(check.results.is_empty());
                    } else if paid {
                        assert_eq!(check.results.len(), n);
                        for (&k, row) in kit.order.iter().zip(&check.results) {
                            assert_eq!(row["result"]["structuredContent"]["value"], kit.samples[k]);
                        }
                        assert_eq!(
                            ordered.get_or_insert_with(|| check.results.clone()),
                            &check.results
                        );
                    }
                }
            }
            if paid {
                let req = Request {
                    args: &saved.args,
                    mode: 2,
                    actor: 4,
                    first: 1,
                };
                let denied = self.compare(market, &seed, anchor, req, (&[], "wrong_terms", false));
                assert!(denied.results.is_empty());
                if !large {
                    faults = guards(market, &seed, &saved, anchor);
                }
            }
        }
        faults
    }
}

fn scale(spec: &Value) -> Cases {
    let mut cases: Cases = serde_json::from_slice(CASES).unwrap();
    let n = spec["orders"].as_u64().unwrap() as usize;
    cases.review.1 = spec["gross"].as_u64().unwrap();
    cases.review.2 = spec["net"].as_u64().unwrap();
    cases.account[0] = spec["grant"].as_u64().unwrap();
    cases.market[0] = spec["need"].as_str().unwrap().into();
    cases.market[1] = spec["product"].as_str().unwrap().into();
    cases.terms[0] = n;
    cases.terms[2] = n * cases.terms[1];
    cases.samples = (0..n)
        .map(|i| format!("{}{i:03}", cases.market[1]).into_bytes())
        .collect();
    cases
}

pub(crate) fn verify(market: &Market<'_>) -> Value {
    let spec: Value = serde_json::from_slice(CASES23).unwrap();
    let baseline: Value = serde_json::from_slice(CONFIG).unwrap();
    let cases: Cases = serde_json::from_slice(CASES).unwrap();
    let mut checks = Checks::default();
    let faults = checks.paid(market, &cases, false);
    checks.paid(market, &scale(&spec["scale"]), true);
    let mut skipped_proof = Evidence::default();
    let (saved, seed) = skipped(market, &mut skipped_proof);
    let request = Request {
        args: &saved.args,
        mode: 2,
        actor: 2,
        first: 15,
    };
    checks.compare(
        market,
        &seed,
        saved.anchor.as_ref().unwrap(),
        request,
        (&[], "not_paid", false),
    );
    let faults = faults + legacy(market, &mut checks);
    assert_eq!(
        checks.metrics.len(),
        spec["bench"].as_array().unwrap().len()
    );
    assert_eq!(checks.metrics[2]["met"][2], true);
    assert_eq!(checks.metrics[2]["met"][3], true);
    assert!(
        checks
            .metrics
            .iter()
            .all(|r| r["size"][3].as_u64().unwrap() < r["full"].as_u64().unwrap())
    );
    let proof = json!({"groups":checks.groups.len(),"totals":checks.totals,"faults":faults,"outcomes":checks.runs.outcomes,
        "sha256":deals::hash(&serde_json::to_vec(&[&checks.groups,&checks.runs.groups]).unwrap())});
    assert_eq!(proof, spec["expected"]);
    json!({"source":baseline["source"],"policy":deals::hash(anchor::POLICY),"checks":proof,"metrics":checks.metrics})
}

fn refuse(market: &Market<'_>, data: &Seed, bytes: &[u8], (code, i): (u32, usize), n: usize) {
    let dir = Root::new(data);
    let files = NAMES.map(|name| dir.0.join(name));
    let out = pinned(
        &dir,
        files.each_ref().map(|p| Some(p.as_path())),
        &market.lab.program,
        &["3", "2", "1"],
        bytes,
    );
    assert_eq!(out.status.code(), Some(1), "{n}");
    assert!(out.stdout.is_empty());
    assert_eq!(out.stderr, format!("[-1,{code},{i}]\n").as_bytes(), "{n}");
    assert_eq!(&dir.read(), data);
}

fn legacy(market: &Market<'_>, checks: &mut Checks) -> usize {
    let old: Value = serde_json::from_slice(super::super::super::super::super::DATA).unwrap();
    let name = old["ids"][0].as_str().unwrap();
    let offer = format!("offer {name} mina 4 mill");
    let mut args = json!({"ids":[name],"purchase":{"v":1,"offers":["#memo",offer],"free":0}});
    digest(&mut args);
    let anchor = Anchor::save(&args).unwrap();
    let seed=[vec![],format!("deposit mina 100\ndeposit mill 100\n#memo\n{offer}\nclaim {name} mill 544158\naccept {name} mina\n").into_bytes()];
    let req = Request {
        args: &args,
        mode: 2,
        actor: 2,
        first: 7,
    };
    let sample = checks.compare(market, &seed, &anchor, req, (&[], "paid", false));
    assert_eq!(
        sample.results[0]["result"]["structuredContent"]["value"],
        "TAX"
    );
    let mut changed = seed.clone();
    let at = changed[1].windows(5).position(|x| x == b"#memo").unwrap();
    changed[1][at + 1] = b'x';
    let updated = anchor.frame(pins(&changed), 7, 2, &[]).unwrap();
    refuse(market, &changed, &updated, (31, 5), 0);
    let mut unmarked = anchor.frame(pins(&seed), 7, 2, &[]).unwrap();
    assert_ne!(unmarked[166] & 128, 0);
    unmarked[166] ^= 128;
    refuse(market, &seed, &unmarked, (26, 0), 1);
    2
}

fn guards(market: &Market<'_>, seed: &Seed, saved: &Approval, anchor: &Anchor) -> usize {
    let mut n = 0;
    let mut deny = |bytes: &[u8], data: &Seed, code: u32, i: usize| {
        refuse(market, data, bytes, (code, i), n);
        n += 1;
    };
    let wire = anchor.frame(pins(seed), 1, 2, &[]).unwrap();
    let missing = anchor.frame(pins(&saved.seed), 1, 2, &[]).unwrap();
    deny(&missing, &saved.seed, 31, 5);
    deny(&missing, seed, 31, 1);
    for (pos, code, idx) in [
        (12, 31, 2),
        (44, 31, 0),
        (76, 31, 1),
        (108, 31, 5),
        (110, 26, 0),
        (118, 26, 0),
        (119, 31, 5),
        (151, 31, 5),
        (159, 31, 5),
        (161, 31, 5),
        (163, 4, 0),
        (166, 26, 0),
        (167, 31, 5),
    ] {
        let mut changed = wire.clone();
        changed[pos] ^= if pos == 166 { 128 } else { 1 };
        deny(&changed, seed, code, idx);
    }
    let mut reordered = anchor
        .frame(pins(seed), 1, 2, &(0..17).rev().collect::<Vec<_>>())
        .unwrap();
    let end = reordered.len();
    reordered[end - 1] = reordered[end - 2];
    deny(&reordered, seed, 26, 16);
    reordered[end - 1] = 17;
    deny(&reordered, seed, 26, 16);
    deny(&packet(&reordered[12..end - 1]), seed, 27, 17);
    deny(&packet(&wire[12..wire.len() - 1]), seed, 27, 0);
    let classes: Value = serde_json::from_slice(ADMISSION).unwrap();
    for key in serde_json::from_value::<Vec<Vec<u8>>>(classes["rejected"].clone()).unwrap() {
        let mut bytes = wire[12..165].to_vec();
        bytes.extend((key.len() as u16).to_le_bytes());
        bytes.extend(key);
        deny(&packet(&bytes), seed, 26, 0);
    }
    let mut bad = saved.args.clone();
    bad["ids"].as_array_mut().unwrap().reverse();
    assert!(Anchor::save(&bad).is_err());
    let mut bad = saved.args.clone();
    bad["purchase"]["free"] = 1.into();
    assert!(Anchor::save(&bad).is_err());
    let mut bad = saved.args.clone();
    bad["purchase"]["offers"]
        .as_array_mut()
        .unwrap()
        .push("#".into());
    assert!(Anchor::save(&bad).is_err());
    assert!(anchor.frame(pins(seed), 1, 2, &[0; 17]).is_err());
    assert!(anchor.frame(pins(seed), 1, 2, &[1]).is_err());
    n
}
