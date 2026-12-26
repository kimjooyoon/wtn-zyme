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
