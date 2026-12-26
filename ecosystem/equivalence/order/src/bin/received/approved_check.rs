use super::*;
use anchor::Approved;
use std::fmt::Write as _;

const DATA: &[u8] = include_bytes!("../../../received.approved.cases.json");
const RULE26: &[u8] = include_bytes!("../../../received.approved.json");

#[derive(Deserialize)]
struct Profile {
    source: String,
    roles: [usize; 2],
    terms: [usize; 4],
    market: [String; 2],
    pins: [String; 3],
    totals: [u64; 5],
    bench: [usize; 3],
}

fn call(peer: &mut Peer, id: u64, method: &str, args: Value) -> Value {
    let mut query = lines(&rpc([(id, method, args)])).pop().unwrap();
    query["params"]["_meta"][LINKS] = true.into();
    let mut bytes = serde_json::to_vec(&query).unwrap();
    bytes.push(b'\n');
    let reply = lines(&peer.exchange(&bytes, 1)).pop().unwrap();
    assert_eq!(reply["id"], id);
    reply
}

fn guard(root: &Root, seed: &Seed) {
    assert_eq!(&root.read(), seed);
    writer(root);
}

fn rejected(reply: &Value) {
    assert_eq!(reply["result"]["isError"], true, "{reply}");
    assert!(reply["result"].get("structuredContent").is_none());
}

struct Purchase {
    args: Value,
    before: Seed,
    ordered: Seed,
    partial: Seed,
    paid: Seed,
}

impl Profile {
    fn purchase(&self, market: &Market<'_>) -> Purchase {
        let wt = &market.pinned.as_ref().unwrap().0;
        let [buyer, seller] = self.roles.map(|r| market.lab.actor(r));
        let [n, price, deposit, limit] = self.terms;
        let [need, prefix] = &self.market;
        let mut catalog = String::new();
        let mut wants = Vec::new();
        for k in 0..n {
            let name = format!("{prefix}{k:02}");
            let proof = format!("sha256-{}", deals::hash(name.as_bytes()));
            writeln!(
                catalog,
                "product {name} by {seller} gives {proof} cost={price}"
            )
            .unwrap();
            wants.push(proof);
        }
        writeln!(
            catalog,
            "need {need} by {buyer} wants {} cost<={}",
            wants.join(" "),
            n * price
        )
        .unwrap();
        let before = [
            catalog.into_bytes(),
            format!("deposit {buyer} {deposit}\n").into_bytes(),
        ];
        assert_eq!(deals::hash(&before[1]), self.pins[0]);
        let root = Root::new(&before);
        let allowance = limit.to_string();
        let mut peer = Peer::open(
            &root,
            wt,
            &[
                ".",
                "mcp",
                "--market-fds",
                "8",
                "9",
                "--ledger-buyer",
                buyer,
                &allowance,
            ],
        );
        assert!(body(&peer.exchange(&header(), 1)).is_empty());
        let pick = json!({"needs":[need],"pick":{"payer":buyer,"sellers":[seller],"reserve":0,"max_cost":n*price,"max_stake":0,"search_approved":true}});
        let row = call(&mut peer, 1, "quotes", pick);
        let links = &row["result"]["_meta"][LINKS]["_links"];
        let quote = &checked(row.clone())["winner"];
        assert_eq!(quote["payer"], buyer);
        assert_eq!(quote["cost"], n * price);
        let verify = &links["verify_purchase"];
        assert_eq!(verify["save_before"], "buy");
        assert_eq!(verify["params"]["name"], "receipts");
        assert_eq!(verify["retry_payment"], false);
        assert_eq!(
            verify["fields"],
            json!([{"path":"/params/arguments/purchase/offers","from_result":"/structuredContent/winner/offers","type":"array","required":true}])
        );
        let mut args = verify["params"]["arguments"].clone();
        args["purchase"]["offers"] = quote["offers"].clone();
        let receipt = &args["purchase"];
        assert_eq!(receipt["v"], 2);
        assert_eq!(receipt["approval"], quote["approval"]);
        assert_eq!(receipt["quote_id"], quote["quote_id"]);
        assert_eq!(receipt["free"], 0);
        Approved::save(&args).unwrap();
        assert!(Anchor::save(&args).is_err());
        let review = &links["review"];
        assert_eq!(review["requires_review"], true);
        assert_eq!(review["params"]["name"], "buy");
        let buy = &review["params"]["arguments"];
        let mut wrong = buy.clone();
        wrong["guard"]["reserve"] = 1.into();
        rejected(&call(&mut peer, 2, "buy", wrong));
        assert_eq!(root.read(), before);
        let other = limited(
            market,
            &root,
            limit as u64,
            buyer,
            &rpc([(3, "buy", buy.clone())]),
        );
        rejected(&lines(body(&other))[0]);
        assert_eq!(root.read(), before);
        let bought = checked(call(&mut peer, 4, "buy", buy.clone()));
        assert_eq!(bought["buyer_remaining"], limit - n * price);
        let mut ordered = before.clone();
        let ids = args["ids"].as_array().unwrap();
        assert_eq!(ids.len(), n);
        for (k, row) in quote["offers"].as_array().unwrap().iter().enumerate() {
            let i = n - 1 - k;
            let key = format!("{need}.{prefix}{i:02}");
            assert_eq!(ids[k], key);
            let line = format!("offer {key} {buyer} {price} {seller} {}", wants[i]);
            assert_eq!(row, &line);
            ordered[1].extend_from_slice(line.as_bytes());
            ordered[1].push(b'\n');
        }
        assert_eq!(root.read(), ordered);
        rejected(&call(&mut peer, 5, "buy", buy.clone()));
        peer.end(None);
        guard(&root, &ordered);
        let give = |key: &Value| {
            let text = key.as_str().unwrap().split_once('.').unwrap().1;
            let delivery =
                checked(root.mcp(wt, "--as", seller, "give", json!({"id":key,"text":text})));
            assert!(delivery["receipt"].is_string());
        };
        let (last, head) = ids.split_last().unwrap();
        for key in head {
            give(key);
        }
        let partial = root.read();
        assert_eq!(deals::hash(&partial[1]), self.pins[1]);
        give(last);
        let paid = root.read();
        assert_eq!(deals::hash(&paid[1]), self.pins[2]);
        assert_eq!(partial[0], before[0]);
        assert_eq!(paid[0], before[0]);
        Purchase {
            args,
            before,
            ordered,
            partial,
            paid,
        }
    }
}

fn full(request: Request<'_>, host: &Value, seed: &Seed, extra: u8) -> Vec<u8> {
    let mut wire = request.wire(host, seed, true);
    let scope = binary(request.args["purchase"]["approval"].as_str().unwrap());
    wire.splice(110..110, [extra, 0].into_iter().chain(scope));
    let size = wire.len() as u32;
    wire[..4].copy_from_slice(&(size - 4).to_le_bytes());
    wire[6] = 26;
    wire[8..12].copy_from_slice(&(size - 12).to_be_bytes());
    wire[12..44].copy_from_slice(&hash(RULE26));
    wire
}

include!("approved_check/trial.rs");
pub(crate) fn verify(market: &Market<'_>) -> Value {
    let profile: Profile = serde_json::from_slice(DATA).unwrap();
    let sale = profile.purchase(market);
    let saved = Approved::save(&sale.args).unwrap();
    let mut proof = Proof::default();
    let [actor, seller] = profile.roles;
    let [n, steps, action] = profile.bench;
    assert_eq!(action, 1);
    assert_eq!(n, profile.terms[0]);
    let q = Request {
        actor,
        args: &sale.args,
        first: 1,
        mode: 2,
    };
    let base = Trial {
        seed: &sale.paid,
        query: q,
        stored: Some((&saved, &[])),
        expect: "paid",
        extra: 0,
    };
    let before = Trial {
        seed: &sale.before,
        expect: "order_unconfirmed",
        stored: None,
        ..base
    }
    .compare(market, &mut proof);
    assert_eq!(before["positions"], json!(vec![Value::Null; n]));
    let ordered = Trial {
        seed: &sale.ordered,
        expect: "not_paid",
        ..base
    }
    .compare(market, &mut proof);
    assert_eq!(ordered["positions"], json!(vec!["offered"; n]));
    let partial = Trial {
        seed: &sale.partial,
        expect: "not_paid",
        ..base
    }
    .compare(market, &mut proof);
    let mut expected = vec![json!(0); n];
    expected[n - 1] = "offered".into();
    assert_eq!(partial["positions"], json!(expected));
    let paid = base.compare(market, &mut proof);
    assert_eq!(paid["positions"], json!(vec![0; n]));
    assert_eq!(paid["rows"], partial["rows"]);
    let mut sums = [0u64; 5];
    for index in paid["positions"].as_array().unwrap() {
        let row = &paid["rows"][index.as_u64().unwrap() as usize];
        for (k, sum) in sums.iter_mut().enumerate() {
            *sum += row[k].as_u64().unwrap();
        }
    }
    assert_eq!(sums, profile.totals);
    assert_eq!(sums[0], sums[1] + sums[2]);
    assert_eq!(sums[2], sums[3] + sums[4]);
    let mut reversed = sale.args.clone();
    reversed["ids"].as_array_mut().unwrap().reverse();
    let slots = (0..n as u8).rev().collect::<Vec<_>>();
    for mode in 0..=2 {
        Trial {
            seed: &sale.partial,
            query: Request {
                mode,
                args: &reversed,
                first: 998,
                ..q
            },
            stored: Some((&saved, &slots)),
            expect: "not_paid",
            ..base
        }
        .compare(market, &mut proof);
    }
    for (actor, expected) in [(seller, "wrong_terms"), (actor, "paid")] {
        Trial {
            query: Request {
                actor,
                mode: 0,
                first: (1 << 53) - 1,
                ..q
            },
            expect: expected,
            ..base
        }
        .compare(market, &mut proof);
    }
    for key in [
        "quote_id",
        "approval",
        "free",
        "offers",
        "duplicate",
        "order",
        "ids",
    ] {
        let mut changed = sale.args.clone();
        let terms = &mut changed["purchase"];
        let verdict = match key {
            "quote_id" | "approval" => {
                terms[key] = "0".repeat(64).into();
                "changed_terms"
            }
            "free" => {
                terms["free"] = 1.into();
                "changed_terms"
            }
            "offers" => {
                terms["offers"].as_array_mut().unwrap().reverse();
                "changed_terms"
            }
            "duplicate" => {
                terms["offers"][1] = terms["offers"][0].clone();
                "duplicate_approval"
            }
            "order" => {
                terms["offers"].as_array_mut().unwrap().pop();
                "incomplete_approval"
            }
            "ids" => {
                changed["ids"][0] = "kit.other".into();
                "id_mismatch"
            }
            _ => unreachable!(),
        };
        assert!(Approved::save(&changed).is_err());
        Trial {
            query: Request {
                args: &changed,
                ..q
            },
            expect: verdict,
            stored: None,
            ..base
        }
        .compare(market, &mut proof);
    }
    let old = legacy(&sale.args);
    let key = old["ids"][0].as_str().unwrap();
    let mut archive = sale.paid.clone();
    archive[1].extend(
        format!(
            "offer {key} {} 2 {}\n",
            market.lab.actor(actor),
            market.lab.actor(seller)
        )
        .as_bytes(),
    );
    let replay = Trial {
        seed: &archive,
        query: Request { args: &old, ..q },
        stored: None,
        expect: "id_mismatch",
        ..base
    }
    .compare(market, &mut proof);
    assert_eq!(replay["positions"][0], "offered");
    assert_eq!(replay["rows"], paid["rows"]);
    let negative = faults(market, &sale, &saved, actor);
    Trial {
        extra: u8::try_from(steps - 1).unwrap(),
        ..base
    }
    .compare(market, &mut proof);
    let metric = &proof.metrics[0];
    assert_eq!(metric["size"][0], steps * (n + 2));
    assert_eq!(metric["met"][2], true);
    assert_eq!(metric["met"][3], true);
    let checks = json!({"calls":proof.calls,"frames":proof.frames,"cases":proof.pairs.len(),"outcomes":proof.outcomes,
        "guard_rejections":3,"faults":negative,"totals":sums,"revisions":profile.pins});
    let series = deals::hash(&serde_json::to_vec(&proof.pairs).unwrap());
    let session = deals::hash(&serde_json::to_vec(&sale.args).unwrap());
    let link = deals::hash(
        &serde_json::to_vec(&json!([
            session,
            series,
            metric["pair"],
            metric["size"],
            metric["raw"],
            metric["full"]
        ]))
        .unwrap(),
    );
    json!({"v":26,"approval":2,"source":profile.source,"scope":"temporary","external_evidence":0,
        "confirmation":{"policy":deals::hash(RULE26),"cases":deals::hash(DATA),"checks":checks,
            "series":series,"session":session,"link":link,"metrics":proof.metrics}})
}
