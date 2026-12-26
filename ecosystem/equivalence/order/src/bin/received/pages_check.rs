use super::*;

const SPEC: &[u8] = include_bytes!("../../../received.pages.json");
const CASES: &[u8] = include_bytes!("../../../received.pages.cases.json");

#[derive(Deserialize)]
struct Cases {
    ids: [String; 3],
    payment: u64,
    actors: [usize; 4],
    owners: [usize; 5],
    limits: Vec<u32>,
    bench: [u32; 2],
    expected: Value,
}

#[derive(Default)]
struct Witness {
    groups: Vec<Value>,
    pages: usize,
    unsupported: usize,
    items: usize,
    hidden: usize,
    refs: usize,
    errors: usize,
    bytes: usize,
    costs: Vec<Value>,
}

#[derive(Clone, Copy)]
struct Query<'a> {
    actor: usize,
    ids: &'a [&'a str],
    op: u8,
    same: u8,
    pages: u16,
    first: u64,
    budget: u32,
}

fn wrap20(data: &[u8]) -> Vec<u8> {
    let mut out = wrap(data);
    out[6] = 20;
    out
}

impl Query<'_> {
    fn encode(&self, seed: &Seed) -> Vec<u8> {
        let mut body = [hash(SPEC), hash(&seed[0]), hash(&seed[1])].concat();
        let mut keys = Vec::new();
        let mut indexes = Vec::new();
        for &id in self.ids {
            let index = keys.iter().position(|&key| key == id).unwrap_or_else(|| {
                keys.push(id);
                keys.len() - 1
            });
            indexes.push(index as u8);
        }
        body.extend(self.pages.to_le_bytes());
        body.extend((keys.len() as u16).to_le_bytes());
        for &id in &keys {
            let len = (u16::from(!id.is_ascii()) << 15) | id.len() as u16;
            body.extend(len.to_le_bytes());
            body.extend(id.as_bytes());
        }
        body.extend(self.first.to_le_bytes());
        body.extend([self.op, self.same]);
        body.extend(self.budget.to_le_bytes());
        if indexes.len() == keys.len() {
            indexes.clear();
        }
        body.extend((indexes.len() as u16).to_le_bytes());
        body.extend(indexes);
        wrap20(&body)
    }

    fn request(&self, seed: &Seed, rows: &[Value], evidence: &mut Witness) -> Vec<u8> {
        let rev = deals::hash(&seed[1]);
        let mut remaining = self.ids;
        let mut calls = Vec::new();
        assert!(!rows.is_empty() && rows.len() <= self.pages as usize);
        for (i, record) in rows.iter().enumerate() {
            assert!(!remaining.is_empty());
            let call = self.first + i as u64;
            assert_eq!(record["id"], call);
            assert!(record.get("error").is_none());
            let mut args = json!({"ids":remaining,"revision":rev});
            if self.op == 2 {
                args["include_text"] = true.into();
            }
            if self.same != 0 {
                args["same_text"] = true.into();
            }
            if self.budget != 0 {
                args["max_bytes"] = self.budget.into();
            }
            let name = if self.op == 0 { "reads" } else { "claims" };
            calls.push((call, name, args));
            let result = &record["result"];
            if result["isError"] == true {
                assert!(self.budget > 0 && result.get("structuredContent").is_none());
                assert_eq!(i + 1, rows.len());
                evidence.errors += 1;
                remaining = &[];
                break;
            }
            let data = &result["structuredContent"];
            assert_eq!(data["revision"], rev);
            let items = data["items"].as_array().unwrap();
            assert!(!items.is_empty() && items.len() <= remaining.len());
            if self.budget == 0 {
                assert!(data.get("next_index").is_none());
                assert_eq!(items.len(), remaining.len());
            } else {
                assert!(serde_json::to_vec(items).unwrap().len() <= self.budget as usize);
                assert_eq!(
                    data.get("next_index"),
                    Some(&json!(
                        (items.len() < remaining.len()).then_some(items.len())
                    ))
                );
            }
            let text = |j: usize| {
                if self.op == 0 {
                    &items[j]
                } else {
                    &items[j]["text"]
                }
            };
            for (j, item) in items.iter().enumerate() {
                if item.get("error").is_some() {
                    assert_eq!(item["id"], remaining[j]);
                    continue;
                }
                if self.op != 0 {
                    assert_eq!(item["claim"], remaining[j]);
                    assert_eq!(item.get("text").is_some(), self.op == 2);
                }
                if let Some(index) = text(j).as_u64() {
                    let slot = usize::try_from(index).unwrap();
                    assert!(slot < j && text(slot).is_string());
                    evidence.refs += 1;
                } else if text(j)["withheld"] == "not_paid" {
                    assert!(data["access"].is_string());
                    assert_eq!(text(j)["sha256"].as_str().unwrap().len(), 64);
                    evidence.hidden += 1;
                }
            }
            evidence.items += items.len();
            remaining = &remaining[items.len()..];
        }
        assert!(remaining.is_empty() || rows.len() == self.pages as usize);
        rpc(calls)
    }

    fn compare(
        &self,
        market: &Market<'_>,
        seed: &Seed,
        evidence: &mut Witness,
        timed: bool,
    ) -> Vec<Value> {
        let wire = self.encode(seed);
        let who = market.lab.actor(self.actor);
        let dir = Root::new(seed);
        let out = held(
            &dir,
            &market.lab.program,
            &["3", &self.actor.to_string(), "1"],
            &wire,
        );
        assert_eq!(&dir.read(), seed);
        let rows = lines(&out);
        let input = self.request(seed, &rows, evidence);
        let public = Root::new(seed);
        let wt = held(
            &public,
            &market.pinned.as_ref().unwrap().0,
            &[".", "mcp", "--market-fds", "8", "9", "--as", who],
            &input,
        );
        assert_eq!(body(&wt), out);
        assert_eq!(&public.read(), seed);
        let linked = Root::new(seed);
        let args = [".", "mcp", "--as", who];
        let other = linked.query(market.linked, &args, &input);
        assert_eq!(body(&other), out);
        assert_eq!(&linked.read(), seed);
        let old = Root::new(seed);
        let original = old.query(&market.lab.wtn, &args, &input);
        assert_eq!(&old.read(), seed);
        let result = body(&original);
        if self.same == 0 {
            assert_eq!(result, out);
        } else {
            let unsupported = lines(result);
            assert_eq!(unsupported.len(), rows.len());
            for (a, b) in unsupported.iter().zip(&rows) {
                assert_eq!(a["id"], b["id"]);
                assert_eq!(a["error"]["code"], -32602);
                assert!(a.get("result").is_none());
            }
            evidence.unsupported += rows.len();
        }
        evidence.groups.push(json!([
            self.actor,
            deals::hash(&wire),
            deals::hash(&input),
            deals::hash(&out),
            deals::hash(result)
        ]));
        evidence.bytes += out.len();
        evidence.pages += rows.len();
        if timed {
            let [ns, rss] = cost_check::measure(market, seed, self.actor, &input, &wire, &out);
            let bytes: usize = input
                .split_inclusive(|c| *c == b'\n')
                .skip(2)
                .map(<[u8]>::len)
                .sum();
            let goals = &market.lab.cases["clock"]["goal"];
            let ratio = goals[2].as_u64().unwrap() as usize;
            let met = [
                ns[0] / ns[1] >= goals[0].as_u64().unwrap(),
                rss[0] / rss[1] >= goals[1].as_u64().unwrap(),
                rows.len() >= ratio,
                bytes / wire.len() >= ratio,
            ];
            evidence.costs.push(json!({"max_bytes":self.budget,"ns":ns,"rss":rss,"size":[rows.len(),1,bytes,wire.len(),out.len()],"met":met}));
        }
        rows.into_iter()
            .map(|mut row| row["result"].take())
            .collect()
    }
}

fn guards(
    market: &Market<'_>,
    seed: &Seed,
    base: Query<'_>,
    legacy: &str,
    seen: &mut Witness,
) -> usize {
    let mut faults = 0;
    let mut reject = |wire: &[u8], code: u32, index: usize| {
        let dir = Root::new(seed);
        let files = NAMES.map(|name| dir.0.join(name));
        let out = pinned(
            &dir,
            files.each_ref().map(|path| Some(path.as_path())),
            &market.lab.program,
            &["3", &base.actor.to_string(), "1"],
            wire,
        );
        assert_eq!(out.status.code(), Some(1), "{faults}");
        assert!(out.stdout.is_empty());
        assert_eq!(
            out.stderr,
            format!("[-1,{code},{index}]\n").as_bytes(),
            "{faults}"
        );
        assert_eq!(&dir.read(), seed);
        faults += 1;
    };
    let good = base.encode(seed);
    for (offset, key) in [(12, 2), (44, 0), (76, 1)] {
        let mut invalid = good.clone();
        invalid[offset] ^= 1;
        reject(&invalid, 31, key);
    }
    for (query, code, index) in [
        (Query { pages: 0, ..base }, 4, 0),
        (Query { pages: 129, ..base }, 4, 0),
        (Query { first: 0, ..base }, 26, 0),
        (
            Query {
                first: 1 << 53,
                ..base
            },
            26,
            0,
        ),
        (
            Query {
                first: (1 << 53) - 127,
                ..base
            },
            26,
            127,
        ),
        (
            Query {
                budget: (1 << 20) + 1,
                ..base
            },
            26,
            0,
        ),
        (Query { op: 3, ..base }, 26, 0),
        (Query { same: 2, ..base }, 26, 0),
        (Query { ids: &[], ..base }, 4, 0),
        (
            Query {
                ids: &[legacy],
                ..base
            },
            26,
            0,
        ),
        (
            Query {
                ids: &["a", legacy],
                pages: 1,
                budget: 1,
                ..base
            },
            26,
            1,
        ),
        (
            Query {
                ids: &["a"; 257],
                ..base
            },
            4,
            0,
        ),
    ] {
        reject(&query.encode(seed), code, index);
    }
    for cut in [1, 2, 3, 6, 8, 16] {
        reject(&wrap20(&good[12..good.len() - cut]), 27, 0);
    }
    reject(
        &wrap20(&[&good[12..], &[0]].concat()),
        27,
        base.pages as usize,
    );
    let mut marked = good.clone();
    marked[113] ^= 0x80;
    reject(&marked, 26, 0);
    let admission: Value = serde_json::from_slice(ADMISSION).unwrap();
    let invalid: Vec<Vec<u8>> = serde_json::from_value(admission["rejected"].clone()).unwrap();
    for id in invalid {
        let mut data = good[12..].to_vec();
        data[100..102].copy_from_slice(&(id.len() as u16).to_le_bytes());
        data.splice(102..102 + base.ids[0].len(), id);
        reject(&wrap20(&data), 26, 0);
    }
    let mut values = Query {
        ids: &["a", "b", "a"],
        ..base
    }
    .encode(seed);
    let n = values.len();
    values[n - 2] = 0;
    reject(&values, 26, 1);
    values[n - 2] = 2;
    reject(&values, 26, 1);
    values[n - 2] = 1;
    values[117] = b'a';
    reject(&values, 26, 1);
    let long = "x".repeat(500);
    let query = Query {
        ids: &[&long],
        ..base
    };
    let reply = query.compare(market, seed, seen, false);
    let bytes = serde_json::to_vec(&reply[0]["structuredContent"]["items"][0])
        .unwrap()
        .len();
    let raw = serde_json::to_vec(&json!({"id":base.first,"jsonrpc":"2.0","result":reply[0]}))
        .unwrap()
        .len()
        + 1;
    let edge = 1 + ((1usize << 18) - raw) / (bytes + 1);
    assert!((1..256).contains(&edge));
    let long_ids = vec![long.as_str(); edge + 1];
    let passing = Query {
        ids: &long_ids[..edge],
        ..base
    }
    .compare(market, seed, seen, false);
    assert_eq!(
        passing[0]["structuredContent"]["items"]
            .as_array()
            .unwrap()
            .len(),
        edge
    );
    reject(
        &Query {
            ids: &long_ids,
            ..base
        }
        .encode(seed),
        4,
        0,
    );
    let chunked = Query {
        ids: &long_ids,
        budget: ((bytes + 1) * 2 + 1) as u32,
        ..base
    };
    let per_page = raw + bytes + 1 + br#","next_index":2"#.len();
    let mut total = 0;
    let over = (0..128)
        .find(|i| {
            total += per_page + (base.first + i).ilog10() as usize - base.first.ilog10() as usize;
            total > 1 << 18
        })
        .unwrap() as usize;
    assert!(over < 128 && over * 2 < long_ids.len());
    reject(&chunked.encode(seed), 4, over);
    let dir = Root::new(seed);
    let (out, _) = dir.run(
        &market.lab.program,
        &["3", &base.actor.to_string()],
        &good,
        false,
    );
    assert_eq!(out.status.code(), Some(1));
    assert!(out.stdout.is_empty());
    assert_eq!(out.stderr, b"[-1,18,0]\n");
    assert_eq!(&dir.read(), seed);
    faults + 1
}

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

pub(super) fn verify(
    market: &Market<'_>,
    delivered: &delivery::Receipts,
    trials: &Trials,
    matches: &[Value],
    legacy: &str,
    receipt: &str,
) -> Value {
    let cases: Cases = serde_json::from_slice(CASES).unwrap();
    let source = market.lab.host["order"][0].as_str().unwrap();
    let [a, b, c, d, _, _, g] = trials.jobs.each_ref().map(String::as_str);
    let mut seen = Witness::default();
    let ids = [b, a, source, c, a, "absent", d, receipt];
    let base = Query {
        actor: 2,
        ids: &ids,
        op: 0,
        same: 0,
        pages: 128,
        first: 1,
        budget: 0,
    };
    buyers(market, &delivered.posted, &cases, base, &mut seen);
    boundaries(market, &delivered.posted, &cases, base, &mut seen);
    let old = Query {
        ids: &[source, legacy, g, source, legacy, g],
        ..base
    };
    originals(market, &delivered.archived, old, &cases, &mut seen);
    let admission: Value = serde_json::from_slice(ADMISSION).unwrap();
    let ascii: Vec<_> = admission["ascii"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_str().unwrap())
        .collect();
    Query {
        ids: &ascii,
        pages: 1,
        first: (1 << 53) - 1,
        ..base
    }
    .compare(market, &delivered.posted, &mut seen, false);
    let faults = guards(market, &delivered.posted, base, legacy, &mut seen) + 1;
    let batch = matches
        .iter()
        .skip(1)
        .map(|r| r["structuredContent"]["ids"][0].as_str().unwrap())
        .collect::<Vec<_>>();
    assert_eq!(batch.len(), 127);
    let orders = Query {
        ids: &batch,
        actor: 4,
        op: 2,
        ..base
    };
    let mut normalized = None;
    for budget in cases.bench {
        let results = Query { budget, ..orders }.compare(market, &delivered.batch, &mut seen, true);
        let mut all = Vec::new();
        for row in results {
            let page = row["structuredContent"]["items"].as_array().unwrap();
            for item in page {
                let mut claim = item.clone();
                if let Some(slot) = claim["text"].as_u64() {
                    claim["text"] = page[slot as usize]["text"].clone();
                }
                if all.len() < 64 {
                    assert_eq!(claim["phase"], "paid");
                    assert_eq!(claim["text"], market.lab.host["order"][6]);
                } else {
                    assert_eq!(claim["phase"], "offered");
                    assert_eq!(claim["text"], Value::Null);
                }
                all.push(claim);
            }
        }
        assert_eq!(all.len(), batch.len());
        if let Some(first) = &normalized {
            assert_eq!(first, &all);
        } else {
            normalized = Some(all);
        }
    }
    let expanded = normalized.unwrap();
    let boundary = Query {
        ids: &[batch[0]; 256],
        ..orders
    }
    .compare(market, &delivered.batch, &mut seen, false);
    assert_eq!(boundary[0]["structuredContent"]["items"][255]["text"], 0);
    let checks = json!({"groups":seen.groups.len(),"pages":seen.pages,"unsupported":seen.unsupported,
        "items":seen.items,"withheld":seen.hidden,"references":seen.refs,"errors":seen.errors,
        "faults":faults,"bytes":seen.bytes,"sha256":deals::hash(&serde_json::to_vec(&seen.groups).unwrap()),
        "expanded":deals::hash(&serde_json::to_vec(&expanded).unwrap()),
        "sizes":seen.costs.iter().map(|trial|&trial["size"]).collect::<Vec<_>>()});
    assert_eq!(checks, cases.expected);
    json!({"policy":deals::hash(SPEC),"checks":checks,"metrics":seen.costs})
}
