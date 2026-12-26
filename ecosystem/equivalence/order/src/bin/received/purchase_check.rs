use super::*;
#[path = "confirm_check.rs"]
pub(super) mod confirmation;

const SPEC: &[u8] = include_bytes!("../../../received.purchase.json");
const CASES: &[u8] = include_bytes!("../../../received.purchase.cases.json");

#[derive(Deserialize)]
struct Cases {
    roles: [usize; 3],
    review: (String, u64, u64),
    market: [String; 3],
    account: [u64; 2],
    terms: [usize; 4],
    samples: Vec<Vec<u8>>,
    judged: [usize; 3],
    states: Vec<(String, usize, [usize; 4])>,
    refuted: [u64; 2],
    expected: Value,
}

struct Kit {
    seed: Seed,
    order: Vec<usize>,
    ids: Vec<String>,
    samples: Vec<String>,
}

fn limited(market: &Market<'_>, root: &Root, limit: u64, who: &str, request: &[u8]) -> Vec<u8> {
    held(
        root,
        &market.pinned.as_ref().unwrap().0,
        &[
            ".",
            "mcp",
            "--market-fds",
            "8",
            "9",
            "--ledger-buyer",
            who,
            &limit.to_string(),
        ],
        request,
    )
}

fn single(
    market: &Market<'_>,
    root: &Root,
    limit: u64,
    who: &str,
    name: &str,
    args: Value,
) -> Value {
    let raw = limited(market, root, limit, who, &rpc([(1, name, args)]));
    let mut rows = lines(body(&raw));
    assert_eq!(rows.len(), 1);
    checked(rows.pop().unwrap())
}

impl Cases {
    fn prepare(&self, market: &Market<'_>) -> Kit {
        self.purchase(market, None)
    }

    fn purchase(&self, market: &Market<'_>, mut saved: Option<&mut confirmation::Approval>) -> Kit {
        let wt = &market.pinned.as_ref().unwrap().0;
        let [pool, buyer, maker] = self.roles.map(|i| market.lab.actor(i));
        let [need, prefix, judge] = &self.market;
        let [grant, collateral] = self.account;
        let [n, price, limit, stake] = self.terms;
        let (question, reward, balance) = &self.review;
        let samples = self
            .samples
            .iter()
            .map(|v| str::from_utf8(v).unwrap().to_string())
            .collect::<Vec<_>>();
        assert_eq!(samples.len(), n);
        let mut catalog = String::new();
        let mut wants = Vec::new();
        let mut ids = Vec::new();
        let mut offers = BTreeMap::new();
        for (i, text) in samples.iter().enumerate() {
            let product = format!("{prefix}{i:02}");
            let mut line = format!("offer {need}.{product} {buyer} {price} {maker}");
            let proof = if self.judged.contains(&i) {
                format!("{question}{i:02}")
            } else {
                let proof = format!("sha256-{}", deals::hash(text.as_bytes()));
                write!(line, " {proof}").unwrap();
                proof
            };
            assert!(offers.insert(line, i).is_none());
            ids.push(format!("{need}.{product}"));
            writeln!(
                catalog,
                "product {product} by {maker} gives {proof} cost={price}"
            )
            .unwrap();
            wants.push(proof);
        }
        writeln!(
            catalog,
            "need {need} by {buyer} wants {} cost<={limit}",
            wants.join(" ")
        )
        .unwrap();
        let wallet =
            format!("deposit {pool} {grant}\ndeposit {maker} {collateral}\njudge {judge}\n");
        let room = Root::new(&[catalog.into_bytes(), wallet.into_bytes()]);
        let consent =
            json!({"id":question,"text":market.lab.host["questions"][0][2],"public":true});
        let result = checked(room.mcp(wt, "--as", buyer, "complain", consent));
        assert_eq!(result["status"], "published");
        let mut args = json!({"id":question,"reward":reward});
        let before = room.read();
        let review = checked(room.mcp(wt, "--sponsor", pool, "review_reward", args.clone()));
        assert_eq!(review["author"], buyer);
        assert_eq!(review["sponsor"], pool);
        assert_eq!(review["net"], *balance);
        assert_eq!(review["text"], market.lab.host["questions"][0][2]);
        assert_eq!(before, room.read());
        args["review_id"] = review["review_id"].clone();
        let earned = checked(room.mcp(wt, "--sponsor", pool, "reward_demand", args.clone()));
        assert_eq!(earned["receipt"], review["receipt"]);
        assert_eq!(earned["net"], *balance);
        let mut paid = before;
        paid[1].extend(
            format!(
                "pay {pool} {buyer} {reward} {}\n",
                earned["receipt"].as_str().unwrap()
            )
            .as_bytes(),
        );
        assert_eq!(room.read(), paid);
        let retry = room.mcp(wt, "--sponsor", pool, "reward_demand", args);
        assert_eq!(retry["result"]["isError"], true);
        let status = checked(room.mcp(wt, "--as", buyer, "reward_status", json!({"id":question})));
        assert_eq!(status["net"], *balance);
        let quote = if let Some(record) = &mut saved {
            record.quote(market, &room, *balance, buyer, need)
        } else {
            single(
                market,
                &room,
                *balance,
                buyer,
                "quote",
                json!({"need":need}),
            )
        };
        assert_eq!(room.read(), paid);
        assert_eq!(quote["payer"], buyer);
        assert_eq!(quote["cost"], limit);
        assert_eq!(quote["stake"], stake);
        assert_eq!(quote["shortfall"], 0);
        assert!(quote["quote_id"].is_string());
        let mut order = Vec::new();
        for event in quote["offers"].as_array().unwrap() {
            let event = event.as_str().unwrap();
            order.push(offers.remove(event).unwrap());
            paid[1].extend(event.as_bytes());
            paid[1].push(b'\n');
        }
        assert!(offers.is_empty());
        let buy = json!({"need":need,"quote_id":quote["quote_id"]});
        if let Some(record) = saved {
            record.submit(market, &room, *balance, buyer, buy);
        } else {
            let sent = single(market, &room, *balance, buyer, "buy", buy);
            assert!(sent["receipt"].is_string());
        }
        let seed = room.read();
        assert_eq!(seed, paid);
        Kit {
            seed,
            order,
            ids,
            samples,
        }
    }
}

impl Kit {
    fn fill(&self, market: &Market<'_>, cases: &Cases, tag: &str, count: usize) -> Seed {
        let [_, buyer, maker] = cases.roles.map(|k| market.lab.actor(k));
        let wt = &market.pinned.as_ref().unwrap().0;
        let room = Root::new(&self.seed);
        for (id, text) in self.ids.iter().zip(&self.samples).take(count) {
            let result = checked(room.mcp(wt, "--as", maker, "give", json!({"id":id,"text":text})));
            assert!(result["receipt"].is_string());
        }
        let [a, b, c] = cases.judged.map(|i| &self.ids[i]);
        let judge = &cases.market[2];
        let mut records = String::new();
        let cancel = match tag {
            "cancel" => 0,
            "mixed" => {
                writeln!(
                    records,
                    "dispute {b} {buyer}\ndispute {c} {buyer}\nrefute {c} {judge}"
                )
                .unwrap();
                11
            }
            "bare" => {
                writeln!(records, "claim {a} {maker}").unwrap();
                self.ids.len()
            }
            "done" => {
                for id in [a, b, c] {
                    writeln!(records, "accept {id} {buyer}").unwrap();
                }
                self.ids.len()
            }
            "empty" | "two" | "open" | "full" | "fresh" => self.ids.len(),
            _ => panic!(),
        };
        for id in &self.ids[cancel..] {
            let result = checked(room.mcp(wt, "--as", buyer, "cancel_want", json!({"id":id})));
            assert_eq!(result["status"], "cancelled");
        }
        let seed = room.read();
        assert_eq!(seed[0], self.seed[0]);
        if records.is_empty() {
            seed
        } else {
            let [refund, award] = cases.refuted;
            add_checked(market, &seed, &records, |i| {
                if tag == "mixed" && i == 2 {
                    json!({"added":1,"by":maker,"claim":"not_paid","gets":{(buyer):refund,(judge):award}})
                } else {
                    json!({"added":1})
                }
            })
        }
    }
}

#[derive(Default)]
struct Evidence {
    records: Vec<Value>,
    sizes: [[usize; 5]; 2],
    totals: [usize; 4],
    measures: Vec<Value>,
}

#[derive(Clone, Copy)]
struct Batch<'a> {
    ids: &'a [&'a str],
    who: usize,
    first: u64,
    skip: u8,
}

fn envelope21(body: &[u8]) -> Vec<u8> {
    let mut result = wrap(body);
    result[6] = 21;
    result
}

impl Batch<'_> {
    fn wire(&self, seed: &Seed) -> Vec<u8> {
        let mut data = [hash(SPEC), hash(&seed[0]), hash(&seed[1])].concat();
        let n = (self.ids.len() as u16).to_le_bytes();
        data.extend(n);
        data.extend(n);
        for &id in self.ids {
            assert!(id.is_ascii());
            data.extend((id.len() as u16).to_le_bytes());
            data.extend(id.as_bytes());
        }
        data.extend(self.first.to_le_bytes());
        data.push(self.skip);
        envelope21(&data)
    }

    fn compare(
        &self,
        market: &Market<'_>,
        seed: &Seed,
        receipt: &Value,
        seen: &mut Evidence,
        measure: bool,
    ) -> Vec<Option<String>> {
        let actor = market.lab.actor(self.who);
        let slots = receipt["positions"].as_array().unwrap();
        assert_eq!(slots.len(), self.ids.len());
        let version = deals::hash(&seed[1]);
        assert_eq!(receipt["revision"], version);
        let mut plan = vec![(
            self.first,
            "receipts",
            json!({"ids":self.ids,"revision":"latest"}),
        )];
        let mut picked = Vec::new();
        for (i, slot) in slots.iter().enumerate() {
            if self.skip == 1 && matches!(slot.as_str(), Some("offered" | "cancelled")) {
                continue;
            }
            plan.push((
                self.first + plan.len() as u64,
                "read",
                json!({"id":self.ids[i]}),
            ));
            picked.push(i);
        }
        plan.push((
            self.first + plan.len() as u64,
            "ledger_head",
            json!({"since":version}),
        ));
        let calls = plan.len();
        let request = rpc(plan);
        let wire = self.wire(seed);
        let root = Root::new(seed);
        let reference = limited(market, &root, 0, actor, &request);
        assert_eq!(&root.read(), seed);
        let expected = body(&reference);
        for peer in [market.lab.wtn.as_path(), market.linked] {
            let public = Root::new(seed);
            let output = public.query(peer, &[".", "mcp", "--ledger-buyer", actor, "0"], &request);
            assert_eq!(body(&output), expected);
            assert_eq!(&public.read(), seed);
        }
        let actual = Root::new(seed);
        let out = held(
            &actual,
            &market.lab.program,
            &["3", &self.who.to_string(), "1"],
            &wire,
        );
        assert_eq!(&actual.read(), seed);
        assert_eq!(out, expected);
        let mut replies = lines(&out);
        assert_eq!(replies.len(), picked.len() + 2);
        for (i, row) in replies.iter().enumerate() {
            assert_eq!(row["id"], self.first + i as u64);
        }
        assert_eq!(checked(replies.pop().unwrap()), json!({"unchanged":true}));
        assert_eq!(&checked(replies.remove(0)), receipt);
        let mut texts = vec![None; self.ids.len()];
        for (index, row) in picked.into_iter().zip(replies) {
            let r = &row["result"];
            if r["isError"] == true {
                assert_eq!(r["_meta"]["io.github.kimjooyoon/buyerRemaining"], 0);
                assert!(r.get("structuredContent").is_none());
                assert!(
                    r["content"][0]["text"]
                        .as_str()
                        .unwrap()
                        .contains(self.ids[index])
                );
            } else {
                texts[index] = Some(checked(row)["value"].as_str().unwrap().to_owned());
            }
        }
        let lengths = [
            calls,
            1,
            request
                .split_inclusive(|c| *c == b'\n')
                .skip(2)
                .map(<[u8]>::len)
                .sum(),
            wire.len(),
            out.len(),
        ];
        for (v, n) in seen.sizes[self.skip as usize].iter_mut().zip(lengths) {
            *v += n;
        }
        seen.records.push(json!([
            deals::hash(&wire),
            deals::hash(&request),
            deals::hash(&out)
        ]));
        if measure {
            let [ns, rss] = cost_check::measure_channel(
                market, seed, self.who, &request, &wire, expected, true,
            );
            let targets = &market.lab.cases["clock"]["goal"];
            let q = targets[2].as_u64().unwrap() as usize;
            let met = [
                ns[0] / ns[1] >= targets[0].as_u64().unwrap(),
                rss[0] / rss[1] >= targets[1].as_u64().unwrap(),
                lengths[0] >= q,
                lengths[2] / lengths[3] >= q,
            ];
            seen.measures
                .push(json!({"ns":ns,"rss":rss,"skip":self.skip,"size":lengths,"met":met}));
        }
        texts
    }
}

fn receipt(market: &Market<'_>, seed: &Seed, query: &Batch<'_>) -> Value {
    let root = Root::new(seed);
    let who = market.lab.actor(query.who);
    let ret = single(
        market,
        &root,
        0,
        who,
        "receipts",
        json!({"ids":query.ids,"revision":"latest"}),
    );
    assert_eq!(&root.read(), seed);
    assert!(ret.get("next_cursor").is_none());
    ret
}

fn reconcile(
    kit: &Kit,
    report: &Value,
    texts: &[Option<String>],
    tag: &str,
    count: usize,
) -> [usize; 4] {
    let mut values = [0; 4];
    let slots = report["positions"].as_array().unwrap();
    for (j, &i) in kit.order.iter().enumerate() {
        let slot = &slots[j];
        let paid = slot.is_number();
        if paid {
            assert_eq!(
                &report["rows"][slot.as_u64().unwrap() as usize],
                &json!([4, 1, 3, 0, 3, 0])
            );
            values[0] += 1;
        }
        let shown = i < count;
        if shown {
            assert_eq!(texts[j].as_ref(), Some(&kit.samples[i]));
            values[1] += 1;
            values[2] += usize::from(!paid);
        } else {
            assert!(texts[j].is_none());
        }
        let empty = matches!(slot.as_str(), Some("offered" | "cancelled"));
        assert!(!empty || !shown);
        values[3] += usize::from(empty);
        if tag == "bare" && i == 2 {
            assert_eq!(slot, "open");
        }
        if tag == "mixed" && (2..=4).contains(&i) {
            assert_eq!(slot, ["open", "disputed", "refuted"][i - 2]);
        }
    }
    values
}

fn guards(
    market: &Market<'_>,
    kit: &Kit,
    case: &Cases,
    base: Batch<'_>,
    seen: &mut Evidence,
) -> usize {
    let seed = &kit.seed;
    let valid = base.wire(seed);
    let mut faults = 0;
    let mut deny = |pair: &Seed, who: usize, wire: &[u8], code: u32, i: usize| {
        let dir = Root::new(pair);
        let names = NAMES.map(|name| dir.0.join(name));
        let out = pinned(
            &dir,
            names.each_ref().map(|path| Some(path.as_path())),
            &market.lab.program,
            &["3", &who.to_string(), "1"],
            wire,
        );
        assert_eq!(out.status.code(), Some(1), "{faults}");
        assert!(out.stdout.is_empty());
        assert_eq!(
            out.stderr,
            format!("[-1,{code},{i}]\n").as_bytes(),
            "{faults}"
        );
        assert_eq!(&dir.read(), pair);
        faults += 1;
    };
    for (offset, index) in [(12, 2), (44, 0), (76, 1)] {
        let mut corrupt = valid.clone();
        corrupt[offset] ^= 1;
        deny(seed, base.who, &corrupt, 31, index);
    }
    let mut bad = valid.clone();
    bad[108] -= 1;
    deny(seed, base.who, &bad, 4, 0);
    for &role in &[case.roles[0], case.roles[2], 4] {
        deny(seed, role, &valid, 18, 0);
    }
    for (request, code, i) in [
        (Batch { ids: &[], ..base }, 4, 0),
        (Batch { first: 0, ..base }, 26, 0),
        (
            Batch {
                first: (1 << 53) - 2,
                ..base
            },
            26,
            2,
        ),
        (Batch { skip: 2, ..base }, 26, 0),
        (
            Batch {
                ids: &[base.ids[0], "missing"],
                ..base
            },
            26,
            1,
        ),
        (
            Batch {
                ids: &[base.ids[0]; 2],
                ..base
            },
            26,
            1,
        ),
    ] {
        deny(seed, base.who, &request.wire(seed), code, i);
    }
    let mut truncated = valid[12..].to_vec();
    truncated.pop();
    deny(seed, base.who, &envelope21(&truncated), 27, 0);
    let trailing = [&valid[12..], &[0]].concat();
    deny(seed, base.who, &envelope21(&trailing), 27, base.ids.len());
    let extra = add(market, seed, "offer foreign pool 4 mill\n");
    let mismatch = Batch {
        ids: &[base.ids[0], "foreign"],
        ..base
    };
    deny(&extra, base.who, &mismatch.wire(&extra), 18, 1);
    let fresh = kit.fill(market, case, "fresh", 1);
    deny(&fresh, base.who, &valid, 31, 1);
    let dir = Root::new(&fresh);
    let actor = market.lab.actor(base.who);
    let result = single(
        market,
        &dir,
        0,
        actor,
        "ledger_head",
        json!({"since":deals::hash(&seed[1])}),
    );
    assert_eq!(result["unchanged"], false);
    assert_eq!(result["revision"], deals::hash(&fresh[1]));
    assert_eq!(dir.read(), fresh);
    let refresh = Batch {
        skip: 1,
        first: (1 << 53) - base.ids.len() as u64 - 2,
        ..base
    };
    let text = refresh.compare(
        market,
        &fresh,
        &receipt(market, &fresh, &refresh),
        seen,
        false,
    );
    assert_eq!(text.iter().filter(|s| s.is_some()).count(), 1);
    let pos = kit.order.iter().position(|&id| id == 0).unwrap();
    assert_eq!(text[pos].as_ref().unwrap(), &kit.samples[0]);
    faults
}

pub(super) fn verify(market: &Market<'_>) -> Value {
    let cases: Cases = serde_json::from_slice(CASES).unwrap();
    let kit = cases.prepare(market);
    let ids = kit
        .order
        .iter()
        .map(|&i| kit.ids[i].as_str())
        .collect::<Vec<_>>();
    let base = Batch {
        ids: &ids,
        who: cases.roles[1],
        first: 1,
        skip: 0,
    };
    let mut seen = Evidence::default();
    let mut states = Vec::new();
    for (tag, count, target) in &cases.states {
        let seed = kit.fill(market, &cases, tag, *count);
        let page = receipt(market, &seed, &base);
        let all = base.compare(market, &seed, &page, &mut seen, tag == "mixed");
        let short =
            Batch { skip: 1, ..base }.compare(market, &seed, &page, &mut seen, tag == "mixed");
        assert_eq!(all, short);
        let observed = reconcile(&kit, &page, &short, tag, *count);
        assert_eq!(&observed, target);
        for (sum, value) in seen.totals.iter_mut().zip(observed) {
            *sum += value;
        }
        states.push(json!([
            tag,
            deals::hash(&seed[1]),
            deals::hash(&serde_json::to_vec(&all).unwrap())
        ]));
    }
    let sizes = seen.sizes;
    let faults = guards(market, &kit, &cases, base, &mut seen);
    let checks = json!({"order":kit.order,"states":states.len(),"totals":seen.totals,"faults":faults,
        "sizes":sizes,"groups":seen.records.len(),"refresh":true,
        "sha256":deals::hash(&serde_json::to_vec(&(states,seen.records)).unwrap())});
    assert_eq!(checks, cases.expected);
    json!({"policy":deals::hash(SPEC),"checks":checks,"mixed":seen.measures})
}
