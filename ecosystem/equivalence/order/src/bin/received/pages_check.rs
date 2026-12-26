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

include!("pages_check/guards.rs");
include!("pages_check/buyers.rs");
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
