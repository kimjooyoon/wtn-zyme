use super::*;

#[path = "anchor.rs"]
mod anchor;
#[path = "follow_check.rs"]
pub(crate) mod follow;
#[path = "span_check.rs"]
pub(crate) mod span;

const CONFIG: &[u8] = include_bytes!("../../../received.confirm.cases.json");
const POLICY: &[u8] = include_bytes!("../../../received.confirm.json");
const LINKS: &str = "io.github.kimjooyoon/links";

#[derive(Default)]
pub(super) struct Approval {
    seed: Seed,
    args: Value,
    buy: Value,
    anchor: Option<anchor::Anchor>,
}

impl Approval {
    pub(super) fn quote(
        &mut self,
        market: &Market<'_>,
        root: &Root,
        limit: u64,
        buyer: &str,
        need: &str,
    ) -> Value {
        let mut calls = lines(&rpc([(1, "quote", json!({"need":need}))]));
        calls[2]["params"]["_meta"][LINKS] = true.into();
        let mut bytes = Vec::new();
        for message in calls {
            serde_json::to_writer(&mut bytes, &message).unwrap();
            bytes.push(b'\n');
        }
        let out = limited(market, root, limit, buyer, &bytes);
        let mut rows = lines(body(&out));
        assert_eq!(rows.len(), 1);
        let row = rows.pop().unwrap();
        let links = &row["result"]["_meta"][LINKS]["_links"];
        let review = &links["review"];
        let verify = &links["verify_purchase"];
        assert_eq!(review["params"]["name"], "buy");
        assert_eq!(review["requires_review"], true);
        assert_eq!(verify["params"]["name"], "receipts");
        assert_eq!(verify["save_before"], "buy");
        assert_eq!(verify["retry_payment"], false);
        assert_eq!(
            verify["fields"],
            json!([{"path":"/params/arguments/purchase/offers","from_result":"/structuredContent/offers","type":"array","required":true}])
        );
        let details = &row["result"]["structuredContent"];
        let mut args = verify["params"]["arguments"].clone();
        let proof = &mut args["purchase"];
        assert_eq!(proof["v"], 1);
        assert_eq!(proof["quote_id"], details["quote_id"]);
        assert_eq!(proof["free"], details["spend"]["free"]);
        proof["offers"] = details["offers"].clone();
        self.anchor = Some(anchor::Anchor::save(&args).unwrap());
        self.seed = root.read();
        self.args = args;
        self.buy = review["params"]["arguments"].clone();
        checked(row)
    }

    pub(super) fn submit(
        &self,
        market: &Market<'_>,
        room: &Root,
        limit: u64,
        buyer: &str,
        expected: Value,
    ) {
        assert_eq!(room.read(), self.seed);
        assert_eq!(self.buy, expected);
        drop(limited(
            market,
            room,
            limit,
            buyer,
            &rpc([(1, "buy", expected)]),
        ));
    }
}

fn binary(hex: &str) -> [u8; 32] {
    assert_eq!(hex.len(), 64);
    std::array::from_fn(|i| u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).unwrap())
}

fn wrap22(data: &[u8]) -> Vec<u8> {
    let mut wire = wrap(data);
    wire[6] = 22;
    wire
}

fn term(host: &Value, keys: &[&str], line: &str) -> Option<Vec<u8>> {
    let mut parts = line.split(' ');
    if parts.next()? != "offer" {
        return None;
    }
    let key = parts.next()?;
    let slot = keys.iter().position(|&k| k == key)?;
    let actors = host["actors"].as_array()?;
    let role = |s: &str| {
        actors
            .iter()
            .position(|v| v == s)
            .and_then(|i| u8::try_from(i).ok())
    };
    let payer = role(parts.next()?)?;
    let text = parts.next()?;
    let amount = text.parse::<u64>().ok()?;
    if amount.to_string() != text {
        return None;
    }
    let maker = role(parts.next()?)?;
    let (tag, suffix) = match parts.next() {
        Some(s) => {
            let (kind, digest) = s.split_once('-')?;
            if digest.len() != 64
                || !digest
                    .bytes()
                    .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
            {
                return None;
            }
            let tag = match kind {
                "sha256" => 2,
                "check" => 3,
                _ => return None,
            };
            (tag, binary(digest).to_vec())
        }
        None => (1, vec![]),
    };
    if parts.next().is_some() {
        return None;
    }
    let mut wire = vec![tag, slot as u8, payer, maker];
    wire.extend(amount.to_le_bytes());
    wire.extend(suffix);
    Some(wire)
}

#[derive(Clone, Copy)]
struct Request<'a> {
    actor: usize,
    args: &'a Value,
    mode: u8,
    first: u64,
}

impl Request<'_> {
    fn wire(&self, host: &Value, seed: &Seed, compact: bool) -> Vec<u8> {
        let mut data = [hash(POLICY), hash(&seed[0]), hash(&seed[1])].concat();
        let mut keys = Vec::new();
        let mut slots = Vec::new();
        for item in self.args["ids"].as_array().unwrap() {
            let name = item.as_str().unwrap();
            let slot = keys.iter().position(|&k| k == name).unwrap_or_else(|| {
                keys.push(name);
                keys.len() - 1
            });
            slots.push(slot as u8);
        }
        data.extend((slots.len() as u16).to_le_bytes());
        data.extend((keys.len() as u16).to_le_bytes());
        for &key in &keys {
            let size = key.len() as u16 | (u16::from(!key.is_ascii()) << 15);
            data.extend(size.to_le_bytes());
            data.extend(key.as_bytes());
        }
        data.extend(slots);
        data.extend(self.first.to_le_bytes());
        data.push(self.mode);
        let p = &self.args["purchase"];
        data.extend(binary(p["quote_id"].as_str().unwrap()));
        data.extend(p["free"].as_u64().unwrap().to_le_bytes());
        let offers = p["offers"].as_array().unwrap();
        data.extend((offers.len() as u16).to_le_bytes());
        for row in offers {
            let line = row.as_str().unwrap();
            if compact && let Some(packet) = term(host, &keys, line) {
                data.extend(packet);
            } else {
                data.push(0);
                data.extend((line.len() as u16).to_le_bytes());
                data.extend(line.as_bytes());
            }
        }
        wrap22(&data)
    }
}

#[derive(Default)]
struct Evidence {
    groups: Vec<Value>,
    outcomes: [usize; 3],
    reasons: BTreeMap<String, usize>,
    bytes: usize,
    metrics: Vec<Value>,
    variants: usize,
}

struct Sample {
    page: Value,
    results: Vec<Value>,
    size: [usize; 5],
    request: Vec<u8>,
    response: Vec<u8>,
}

impl Request<'_> {
    fn compare(
        &self,
        market: &Market<'_>,
        seed: &Seed,
        expected: &str,
        evidence: &mut Evidence,
        measure: bool,
    ) -> Sample {
        let buyer = market.lab.actor(self.actor);
        let query = Root::new(seed);
        let page = single(market, &query, 0, buyer, "receipts", self.args.clone());
        assert_eq!(&query.read(), seed);
        assert_eq!(page["revision"], deals::hash(&seed[1]));
        let labels = &page["purchase"];
        let slots = page["positions"].as_array().unwrap();
        let ids = self.args["ids"].as_array().unwrap();
        assert_eq!(ids.len(), slots.len());
        assert_eq!(labels["v"], 1);
        assert_eq!(labels["orders"], ids.len());
        assert_eq!(labels["retry_payment"], false);
        assert_eq!(labels["quote_id"], self.args["purchase"]["quote_id"]);
        assert_eq!(labels["submission"], "unproven");
        assert_eq!(labels["funding"], "unverified");
        assert_eq!(labels["content"], "unchecked");
        let verdict = match expected {
            "paid" => 0,
            "not_paid" => 1,
            _ => 2,
        };
        assert_eq!(labels["payment"], ["paid", "not_paid", "unknown"][verdict]);
        evidence.outcomes[verdict] += 1;
        if verdict == 2 {
            assert_eq!(labels["reason"], expected);
            *evidence.reasons.entry(expected.to_string()).or_default() += 1;
        } else {
            assert!(labels.get("reason").is_none());
        }
        let mut commands = vec![(self.first, "receipts", self.args.clone())];
        let follow = verdict != 2 && self.mode != 0;
        if follow {
            let mut count = 0;
            for row in self.args["purchase"]["offers"].as_array().unwrap() {
                let line = row.as_str().unwrap();
                if line.starts_with('#') {
                    continue;
                }
                let name = line.split(' ').nth(1).unwrap();
                let index = ids.iter().position(|key| key == name).unwrap();
                count += 1;
                if self.mode == 2 && matches!(slots[index].as_str(), Some("offered" | "cancelled"))
                {
                    continue;
                }
                commands.push((
                    self.first + commands.len() as u64,
                    "read",
                    json!({"id":name}),
                ));
            }
            assert_eq!(count, ids.len());
            commands.push((
                self.first + commands.len() as u64,
                "ledger_head",
                json!({"since":page["revision"]}),
            ));
        }
        let calls = commands.len();
        let request = rpc(commands);
        let public = Root::new(seed);
        let response = limited(market, &public, 0, buyer, &request);
        assert_eq!(&public.read(), seed);
        let out = body(&response);
        let compact = self.wire(&market.lab.host, seed, true);
        let plain = self.wire(&market.lab.host, seed, false);
        for wire in [&compact, &plain] {
            let root = Root::new(seed);
            let actual = held(
                &root,
                &market.lab.program,
                &["3", &self.actor.to_string(), "1"],
                wire,
            );
            assert_eq!(&root.read(), seed);
            assert_eq!(actual.len(), out.len(), "{expected}");
            assert_eq!(deals::hash(&actual), deals::hash(out), "{expected}");
            assert_eq!(actual, out);
        }
        let mut results = lines(out);
        assert_eq!(results.len(), calls);
        assert_eq!(checked(results.remove(0)), page);
        if follow {
            assert_eq!(checked(results.pop().unwrap()), json!({"unchanged":true}));
        }
        let bytes = request
            .split_inclusive(|c| *c == b'\n')
            .skip(2)
            .map(<[u8]>::len)
            .sum::<usize>();
        let size = [calls, 1, bytes, compact.len(), out.len()];
        evidence.bytes += out.len();
        evidence.variants += usize::from(plain != compact);
        evidence.groups.push(json!([
            self.actor,
            deals::hash(&request),
            deals::hash(&compact),
            deals::hash(&plain),
            deals::hash(out)
        ]));
        if measure {
            let [ns, rss] = cost_check::measure_channel(
                market, seed, self.actor, &request, &compact, out, true,
            );
            let goals = &market.lab.cases["clock"]["goal"];
            let rate = goals[2].as_u64().unwrap() as usize;
            let met = [
                ns[0] / ns[1] >= goals[0].as_u64().unwrap(),
                rss[0] / rss[1] >= goals[1].as_u64().unwrap(),
                calls >= rate,
                bytes / compact.len() >= rate,
            ];
            evidence
                .metrics
                .push(json!({"size":size,"plain":plain.len(),"ns":ns,"rss":rss,"met":met}));
        }
        Sample {
            page,
            results,
            size,
            request,
            response,
        }
    }
}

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

fn skipped(market: &Market<'_>, proof: &mut Evidence) -> (Approval, Seed) {
    let room=Root::new(&[b"product low by mill gives item cost=4\nproduct alt by lee gives item cost=7\nneed box by mina wants item\n".to_vec(),
        b"deposit mina 100\ndeposit mill 100\noffer old.low mina 4 mill\nday\nday\ncancel old.low mina\n".to_vec()]);
    let before = room.read();
    let denied = limited(
        market,
        &room,
        100,
        "mina",
        &rpc([(1, "quote", json!({"need":"box"}))]),
    );
    let record = lines(body(&denied)).remove(0);
    assert_eq!(record["result"]["isError"], true);
    assert_eq!(
        record["result"]["_meta"]["io.github.kimjooyoon/buyerRemaining"],
        92
    );
    assert!(
        record["result"]["content"][0]["text"]
            .as_str()
            .unwrap()
            .ends_with("lee needs 28 for the bond, and has 0")
    );
    assert_eq!(room.read(), before);
    room.add(&market.pinned.as_ref().unwrap().0, "deposit lee 40");
    let mut saved = Approval::default();
    let quote = saved.quote(market, &room, 100, "mina", "box");
    let fields = &quote["offers"];
    assert_eq!(fields.as_array().unwrap().len(), 2);
    assert_eq!(saved.args["ids"], json!(["box.alt"]));
    assert!(
        fields
            .as_array()
            .unwrap()
            .iter()
            .any(|row| row.as_str().unwrap().starts_with('#'))
    );
    saved.submit(
        market,
        &room,
        100,
        "mina",
        json!({"need":"box","quote_id":quote["quote_id"]}),
    );
    let seed = room.read();
    let mut expected = saved.seed.clone();
    for line in fields.as_array().unwrap() {
        expected[1].extend(line.as_str().unwrap().as_bytes());
        expected[1].push(b'\n');
    }
    assert_eq!(seed, expected);
    let base = Request {
        args: &saved.args,
        mode: 2,
        actor: 2,
        first: 15,
    };
    let result = base.compare(market, &seed, "not_paid", proof, false);
    assert!(result.results.is_empty());
    let mut omit = saved.args.clone();
    omit["purchase"]["offers"]
        .as_array_mut()
        .unwrap()
        .retain(|s| !s.as_str().unwrap().starts_with('#'));
    Request {
        args: &omit,
        ..base
    }
    .compare(market, &seed, "changed_terms", proof, false);
    assert_eq!(room.read(), seed);
    let denied = single(
        market,
        &room,
        0,
        "mina",
        "ledger_head",
        json!({"since":deals::hash(&saved.seed[1])}),
    );
    assert_eq!(denied["unchanged"], false);
    assert_eq!(denied["revision"], deals::hash(&seed[1]));
    assert_eq!(room.read(), seed);
    (saved, seed)
}

fn guards(
    market: &Market<'_>,
    seed: &Seed,
    prior: &Seed,
    base: Request<'_>,
    seen: &mut Evidence,
) -> usize {
    let host = &market.lab.host;
    let mut n = 0;
    let mut reject = |wire: &[u8], code: u32, i: usize| {
        let dir = Root::new(seed);
        let files = NAMES.map(|name| dir.0.join(name));
        let out = pinned(
            &dir,
            files.each_ref().map(|p| Some(p.as_path())),
            &market.lab.program,
            &["3", "2", "1"],
            wire,
        );
        assert_eq!(out.status.code(), Some(1), "{n}");
        assert!(out.stdout.is_empty());
        assert_eq!(out.stderr, format!("[-1,{code},{i}]\n").as_bytes(), "{n}");
        assert_eq!(&dir.read(), seed);
        n += 1;
    };
    let full = base.wire(host, seed, true);
    reject(&base.wire(host, prior, true), 31, 1);
    for (pos, index) in [(12, 2), (44, 0), (76, 1)] {
        let mut changed = full.clone();
        changed[pos] ^= 1;
        reject(&changed, 31, index);
    }
    let ids = base.args["ids"].as_array().unwrap();
    let count = ids.len();
    let start = 112
        + ids
            .iter()
            .map(|id| id.as_str().unwrap().len() + 2)
            .sum::<usize>();
    let mode = start + count + 8;
    let header = mode + 41;
    let term = header + 2;
    assert_eq!(full[term], 2);
    for (i, value, code, index) in [
        (108, 0, 4, 0),
        (108, 129, 4, 0),
        (start, 255, 26, 0),
        (start + 1, 0, 26, 1),
        (mode, 3, 26, 0),
        (mode - 8, 0, 26, 0),
        (header, 0, 4, 0),
        (header + 1, 1, 4, 0),
        (term, 4, 26, 0),
        (term + 1, 255, 26, 0),
        (term + 2, 0, 26, 0),
        (term + 3, 9, 26, 0),
    ] {
        let mut changed = full.clone();
        changed[i] = value;
        reject(&changed, code, index);
    }
    for cut in [1, 4, 12, 42, 132] {
        reject(&wrap22(&full[12..full.len() - cut]), 27, 0);
    }
    reject(&wrap22(&[&full[12..], &[1]].concat()), 27, count);
    reject(
        &Request {
            first: (1 << 53) - 1,
            ..base
        }
        .wire(host, seed, true),
        26,
        1,
    );
    for line in ["", "\n", "offer x\npay x", "abc\r", "\0"] {
        let mut args = base.args.clone();
        args["purchase"]["offers"][0] = line.into();
        reject(
            &Request {
                args: &args,
                ..base
            }
            .wire(host, seed, false),
            26,
            0,
        );
    }
    let classes: Value = serde_json::from_slice(ADMISSION).unwrap();
    let bytes: Vec<Vec<u8>> = serde_json::from_value(classes["rejected"].clone()).unwrap();
    for id in bytes {
        let mut data = full[12..].to_vec();
        data[100..102].copy_from_slice(&(id.len() as u16).to_le_bytes());
        data.splice(102..102 + ids[0].as_str().unwrap().len(), id);
        reject(&wrap22(&data), 26, 0);
    }
    let old: Value = serde_json::from_slice(super::super::super::super::DATA).unwrap();
    let name = old["ids"][0].as_str().unwrap();
    assert!(!name.is_ascii());
    for line in [
        format!("{name} kit.p16 mina 4 mill"),
        format!("offer {name} mina 4 mill"),
        format!("offer kit.p16 {name} 4 mill"),
        format!("offer kit.p16 mina 4 {name}"),
        format!("offer kit.p16 mina 4 mill {name}"),
    ] {
        let mut args = base.args.clone();
        args["purchase"]["offers"][0] = line.into();
        let raw = Request {
            args: &args,
            ..base
        }
        .wire(host, seed, false);
        reject(&raw, 26, 0);
    }
    let mut malformed = base.wire(host, seed, false);
    assert_eq!(malformed[term], 0);
    malformed[term + 3] = 0xff;
    reject(&malformed, 26, 0);
    let mut legacy = json!({"ids":[name],"purchase":{"v":1,"free":0,"offers":[format!("offer {name} mina 4 mill")]}});
    digest(&mut legacy);
    let check = Request {
        args: &legacy,
        ..base
    };
    reject(&check.wire(host, seed, true), 26, 0);
    let mut marker = check.wire(host, seed, true);
    marker[113] ^= 0x80;
    reject(&marker, 26, 0);
    let archived = add(
        market,
        seed,
        &format!("offer {name} mina 4 mill\nclaim {name} mill 544158\naccept {name} mina\n"),
    );
    let result = check.compare(market, &archived, "paid", seen, false);
    assert_eq!(
        result.results[0]["result"]["structuredContent"]["value"],
        "TAX"
    );
    n
}

fn peers(market: &Market<'_>, seed: &Seed, base: Request<'_>) -> Value {
    let request = rpc([(1, "receipts", base.args.clone())]);
    let buyer = market.lab.actor(base.actor);
    let mut hashes = Vec::new();
    for older in [market.lab.wtn.as_path(), market.linked] {
        let root = Root::new(seed);
        let out = root.query(older, &[".", "mcp", "--ledger-buyer", buyer, "0"], &request);
        let records = lines(body(&out));
        assert_eq!(records.len(), 1);
        assert_eq!(records[0]["error"]["code"], -32602);
        assert_eq!(&root.read(), seed);
        hashes.push(deals::hash(body(&out)));
    }
    let current = &market.pinned.as_ref().unwrap().0;
    for (pinned, why) in [(false, "market_unverified"), (true, "identity_required")] {
        let root = Root::new(seed);
        let output = if pinned {
            held(
                &root,
                current,
                &[".", "mcp", "--market-fds", "8", "9"],
                &request,
            )
        } else {
            root.query(
                current,
                &[".", "mcp", "--ledger-buyer", buyer, "0"],
                &request,
            )
        };
        let p = checked(lines(body(&output)).remove(0));
        assert_eq!(p["purchase"]["payment"], "unknown");
        assert_eq!(p["purchase"]["reason"], why);
        assert_eq!(p["purchase"]["retry_payment"], false);
        assert_eq!(&root.read(), seed);
        hashes.push(deals::hash(body(&output)));
    }
    json!(deals::hash(&serde_json::to_vec(&hashes).unwrap()))
}
