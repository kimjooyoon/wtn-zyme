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
