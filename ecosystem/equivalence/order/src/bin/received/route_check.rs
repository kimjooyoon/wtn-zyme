use super::*;
#[path = "reuse_check.rs"]
mod delivery;
#[path = "pages_check.rs"]
mod pages;
#[path = "purchase_check.rs"]
mod purchase;
use std::{collections::BTreeSet, fmt::Write as _};

const POLICY: &[u8] = include_bytes!("../../../received.match.json");
const INPUT: &[u8] = include_bytes!("../../../received.match.cases.json");
const PUBLIC: &[u8] = include_bytes!("../../../received.held.json");
const ADMISSION: &[u8] = include_bytes!("../../../received.earn.cases.json");

#[derive(Deserialize)]
struct Trials {
    maker: usize,
    jobs: [String; 7],
    amounts: [u64; 7],
    funds: [u64; 2],
    totals: [u64; 4],
    earned: [u64; 3],
    scale: [usize; 5],
    labels: [String; 2],
    default: [u64; 5],
    expected: Value,
}

#[derive(Clone, Copy)]
struct Search<'a> {
    role: usize,
    source: &'a str,
    opts: [u64; 5],
    cursor: &'a str,
}

impl Search<'_> {
    fn packet(&self, seed: &Seed) -> Vec<u8> {
        let [pages, first, limit, ids, floor] = self.opts;
        let mut data = [hash(POLICY), hash(&seed[0]), hash(&seed[1])].concat();
        data.extend((pages as u16).to_le_bytes());
        data.extend(1u16.to_le_bytes());
        let code = (self.source.len() as u16) | (u16::from(!self.source.is_ascii()) << 15);
        data.extend(code.to_le_bytes());
        data.extend(self.source.as_bytes());
        data.extend(first.to_le_bytes());
        data.extend((floor as u32).to_le_bytes());
        data.extend([limit as u8, ids as u8]);
        data.extend((self.cursor.len() as u16).to_le_bytes());
        data.extend(self.cursor.as_bytes());
        wrap_search(&data)
    }

    fn request(&self, who: &str, seed: &Seed, rows: &[Value]) -> Vec<u8> {
        let [pages, first, limit, ids, floor] = self.opts;
        assert!(!rows.is_empty() && rows.len() <= pages as usize);
        let revision = deals::hash(&seed[1]);
        let mut next = Some(self.cursor);
        let mut found = BTreeSet::new();
        let mut calls = Vec::new();
        for (i, row) in rows.iter().enumerate() {
            assert_eq!(row["id"], first + i as u64);
            let mut args = json!({"who":who,"source":self.source,"limit":limit,"ids_only":ids==1,"min_earned":floor,"revision":revision});
            let cursor = next.take().unwrap();
            assert!(found.insert(cursor));
            if !cursor.is_empty() {
                args["cursor"] = cursor.into();
            }
            calls.push((first + i as u64, "match_paid", args));
            assert!(row.get("error").is_none());
            let ret = &row["result"];
            if ret["isError"] == true {
                assert_eq!(rows.len(), 1);
                assert!(ret.get("structuredContent").is_none());
                continue;
            }
            let data = &ret["structuredContent"];
            assert_eq!(data["revision"], revision);
            assert_eq!(data["source"], self.source);
            assert!(data["scanned"].as_u64().unwrap() <= 256);
            assert!(
                data[if ids == 1 { "ids" } else { "items" }]
                    .as_array()
                    .unwrap()
                    .len()
                    <= limit as usize
            );
            next = data["next_cursor"].as_str();
            if next.is_none() {
                assert_eq!(data["next_cursor"], Value::Null);
            }
        }
        assert!(rows.len() == pages as usize || next.is_none());
        rpc(calls)
    }

    fn compare(
        &self,
        market: &Market<'_>,
        seed: &Seed,
        proof: &mut Evidence,
        measure: bool,
    ) -> Vec<Value> {
        let who = market.lab.actor(self.role);
        let wire = self.packet(seed);
        let actual = Root::new(seed);
        let out = held(
            &actual,
            &market.lab.program,
            &["3", &self.role.to_string(), "1"],
            &wire,
        );
        assert_eq!(&actual.read(), seed);
        let records = lines(&out);
        let request = self.request(who, seed, &records);
        for wt in [market.lab.wtn.as_path(), market.linked] {
            let dir = Root::new(seed);
            let baseline = dir.query(wt, &[".", "mcp", "--as", who], &request);
            assert_eq!(body(&baseline), out, "{}", self.source);
            assert_eq!(&dir.read(), seed);
        }
        let dir = Root::new(seed);
        let baseline = held(
            &dir,
            &market.pinned.as_ref().unwrap().0,
            &[".", "mcp", "--market-fds", "8", "9", "--as", who],
            &request,
        );
        assert_eq!(body(&baseline), out);
        assert_eq!(&dir.read(), seed);
        proof.pages += records.len();
        proof.bytes += out.len();
        proof.records.push(json!([
            self.role,
            deals::hash(&wire),
            deals::hash(&request),
            deals::hash(&out)
        ]));
        if measure {
            let [ns, rss] = cost_check::measure(market, seed, self.role, &request, &wire, &out);
            let bytes: usize = request
                .split_inclusive(|b| *b == b'\n')
                .skip(2)
                .map(<[u8]>::len)
                .sum();
            let goals = &market.lab.cases["clock"]["goal"];
            let input = goals[2].as_u64().unwrap() as usize;
            let met = [
                ns[0] / ns[1] >= goals[0].as_u64().unwrap(),
                rss[0] / rss[1] >= goals[1].as_u64().unwrap(),
                records.len() >= input,
                bytes / wire.len() >= input,
            ];
            assert!(met[2] && met[3]);
            proof.metrics = json!({"ns":ns,"rss":rss,"size":[records.len(),1,bytes,wire.len(),out.len()],"met":met});
        }
        records
            .into_iter()
            .map(|mut row| row["result"].take())
            .collect()
    }
}

fn wrap_search(data: &[u8]) -> Vec<u8> {
    let mut frame = wrap(data);
    frame[6] = 18;
    frame
}

#[derive(Default)]
struct Evidence {
    records: Vec<Value>,
    pages: usize,
    bytes: usize,
    metrics: Value,
}

fn add(market: &Market<'_>, seed: &Seed, events: &str) -> Seed {
    add_checked(market, seed, events, |_| json!({"added":1}))
}

fn add_checked(
    market: &Market<'_>,
    seed: &Seed,
    events: &str,
    answer: impl Fn(usize) -> Value,
) -> Seed {
    let mut input = String::new();
    for line in events.lines() {
        writeln!(input, "add {line}").unwrap();
    }
    let mut expected = seed.clone();
    expected[1].extend(events.as_bytes());
    for wt in [
        market.lab.wtn.as_path(),
        market.linked,
        &market.pinned.as_ref().unwrap().0,
    ] {
        let dir = Root::new(seed);
        let replies = dir.batch(wt, &input);
        for (i, entry) in replies.iter().enumerate() {
            assert_eq!(entry, &answer(i), "{i}");
        }
        assert_eq!(dir.read(), expected);
    }
    expected
}

fn orders(market: &Market<'_>, cases: &Trials, seed: &Seed, proof: &str, other: &str) -> Seed {
    let [a, b, c, d, e, f, g] = &cases.jobs;
    let [va, vb, vc, vd, ve, vf, vg] = cases.amounts;
    let [grant, deposit] = cases.funds;
    let [pool, buyer, maker, second] = [1, 2, 3, 4].map(|i| market.lab.actor(i));
    let events = format!(
        "offer {a} {buyer} {va} {maker} {proof}\ngrant {second} {grant}\ndeposit {second} {deposit}\noffer {b} {second} {vb} {maker} {proof}\noffer {c} {pool} {vc} {proof}\noffer {d} {maker} {vd} {proof}\noffer {e} {pool} {ve} {second} {proof}\noffer {f} {pool} {vf}\noffer {g} {pool} {vg} {other}\n"
    );
    add(market, seed, &events)
}

fn dense(market: &Market<'_>, cases: &Trials, seed: &Seed, proof: &str, other: &str) -> Seed {
    let [skip, hits, big, small, deposit] = cases.scale;
    let [miss, hit] = &cases.labels;
    let payer = market.lab.actor(4);
    let maker = market.lab.actor(cases.maker);
    let mut events = format!("deposit {payer} {deposit}\n");
    for i in 0..skip {
        writeln!(events, "offer {miss}{i:03} {payer} {big} {other}").unwrap();
    }
    for i in 0..hits {
        let owner = if i % 2 == 1 {
            format!(" {maker}")
        } else {
            String::new()
        };
        writeln!(events, "offer {hit}{i:03} {payer} {small}{owner} {proof}").unwrap();
    }
    add(market, seed, &events)
}

fn rejects(market: &Market<'_>, seed: &Seed, base: Search<'_>, legacy: &str) -> usize {
    let mut faults = 0;
    let mut reject = |packet: &[u8], code: u32, index: usize| {
        let dir = Root::new(seed);
        let paths = NAMES.map(|name| dir.0.join(name));
        let out = pinned(
            &dir,
            paths.each_ref().map(|p| Some(p.as_path())),
            &market.lab.program,
            &["3", &base.role.to_string(), "1"],
            packet,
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
    let good = base.packet(seed);
    for (pos, index) in [(12, 2), (44, 0), (76, 1)] {
        let mut corrupt = good.clone();
        corrupt[pos] ^= 1;
        reject(&corrupt, 31, index);
    }
    for (pos, value, code, index) in [
        (0, 0, 4, 0),
        (0, 129, 4, 0),
        (1, 0, 26, 0),
        (1, 1 << 53, 26, 0),
        (1, (1 << 53) - 127, 26, 127),
        (2, 0, 26, 0),
        (2, 65, 26, 0),
        (3, 2, 26, 0),
        (4, 1_000_000_001, 26, 0),
    ] {
        let mut changed = base;
        changed.opts[pos] = value;
        reject(&changed.packet(seed), code, index);
    }
    for cursor in ["x", "0000000000 ", "123456789A p", "9999999959 absent"] {
        reject(&Search { cursor, ..base }.packet(seed), 26, 0);
    }
    for drop in [1, 3, 6, 12, 17] {
        reject(&wrap_search(&good[12..good.len() - drop]), 27, 0);
    }
    reject(
        &wrap_search(&[&good[12..], &[0]].concat()),
        27,
        base.opts[0] as usize,
    );
    let admission: Value = serde_json::from_slice(ADMISSION).unwrap();
    let bad: Vec<Vec<u8>> = serde_json::from_value(admission["rejected"].clone()).unwrap();
    for bytes in bad {
        let mut content = good[12..].to_vec();
        content[100..102].copy_from_slice(&(bytes.len() as u16).to_le_bytes());
        content.splice(102..102 + base.source.len(), bytes);
        reject(&wrap_search(&content), 26, 0);
    }
    let mut marker = good.clone();
    marker[113] ^= 0x80;
    reject(&marker, 26, 0);
    let mut archived = Search {
        source: legacy,
        ..base
    }
    .packet(seed);
    reject(&archived, 26, 0);
    archived[113] ^= 0x80;
    reject(&archived, 26, 0);
    let dir = Root::new(seed);
    let (bad, _) = dir.run(&market.lab.program, &["3", "3"], &good, false);
    assert_eq!(bad.status.code(), Some(1));
    assert!(bad.stdout.is_empty());
    assert_eq!(bad.stderr, b"[-1,18,0]\n");
    assert_eq!(&dir.read(), seed);
    faults + 1
}

pub(crate) fn current(lab: &Lab, version: u8) -> Value {
    assert!(lab.linked.is_none());
    let before = lab.stamp();
    let config: Scenario = serde_json::from_slice(CASES).unwrap();
    let format = serde_json::from_slice(FORMAT).unwrap();
    let bound = candidate(&config.env).unwrap();
    assert_eq!(bound.0, lab.wtn);
    assert_eq!(bound.1, before[0]);
    let market = Market {
        lab,
        linked: &lab.wtn,
        pinned: Some(bound),
        spec: &format,
        cases: config,
    };
    let mut result = match version {
        25 => purchase::confirmation::follow::current::verify(&market),
        26 => purchase::confirmation::follow::approved::verify(&market),
        _ => unreachable!(),
    };
    assert_eq!(before, lab.stamp());
    result["loaded"] = json!([before[0], before[1]]);
    result
}

pub(crate) fn verify(lab: &Lab, mode: u8) -> Value {
    let before = lab.stamp();
    let cases: Trials = serde_json::from_slice(INPUT).unwrap();
    let config: Scenario = serde_json::from_slice(CASES).unwrap();
    let format = serde_json::from_slice(FORMAT).unwrap();
    let market = Market {
        lab,
        linked: &lab.linked.as_ref().unwrap().0,
        pinned: candidate(&config.env),
        spec: &format,
        cases: config,
    };
    let public: Value = serde_json::from_slice(PUBLIC).unwrap();
    if matches!(mode, 22..=25) {
        let verified = if mode == 25 {
            purchase::confirmation::follow::sequence::verify(&market)
        } else if mode == 24 {
            purchase::confirmation::follow::verify(&market)
        } else if mode == 23 {
            purchase::confirmation::span::verify(&market)
        } else {
            purchase::confirmation::verify(&market)
        };
        let (host, digest) = market.pinned.as_ref().unwrap();
        assert_eq!(&fingerprint(host), digest);
        assert_eq!(before, lab.stamp());
        return json!({"v":mode,"source":[lab.cases["reference"],env::var("WTN_INSPECT_PIN").unwrap(),verified["source"]],
            "loaded":[before[0],before[2],digest,before[1]],"confirmation":verified,"external_evidence":0});
    }
    if mode == 21 {
        let purchase = purchase::verify(&market);
        let (host, digest) = market.pinned.as_ref().unwrap();
        assert_eq!(&fingerprint(host), digest);
        assert_eq!(before, lab.stamp());
        return json!({"v":mode,"source":[lab.cases["reference"],env::var("WTN_INSPECT_PIN").unwrap(),public["source"]],
         "loaded":[before[0],before[2],digest,before[1]],"purchase":purchase,"external_evidence":0});
    }
    let seed = lab.setup(lab.host["deposit"][1].as_u64().unwrap());
    let (paid, receipt) = lab.pay(&seed, 0, lab.host["review"][0].as_u64().unwrap());
    let (offered, first) = lab.first(&paid);
    let order = &lab.host["order"];
    let source = order[0].as_str().unwrap();
    let proof = format!(
        "check-{}",
        deals::hash(order[4].as_str().unwrap().as_bytes())
    );
    let other = format!(
        "sha256-{}",
        deals::hash(order[6].as_str().unwrap().as_bytes())
    );
    let fresh = orders(&market, &cases, &first, &proof, &other);
    let bulk = dense(&market, &cases, &first, &proof, &other);
    let mut seen = Evidence::default();
    let base = Search {
        role: cases.maker,
        source,
        opts: cases.default,
        cursor: "",
    };
    for (ledger, task) in [
        (&offered, base),
        (&first, Search { role: 2, ..base }),
        (
            &fresh,
            Search {
                source: &receipt,
                ..base
            },
        ),
        (
            &fresh,
            Search {
                source: "absent",
                ..base
            },
        ),
    ] {
        let errors = task.compare(&market, ledger, &mut seen, false);
        assert_eq!(errors[0]["isError"], true);
    }
    let empty = base.compare(&market, &first, &mut seen, false);
    assert_eq!(empty[0]["structuredContent"]["items"], json!([]));
    let direct = base.compare(&market, &fresh, &mut seen, false);
    let summary = &direct[0]["structuredContent"];
    assert_eq!(direct.len(), 1);
    for (key, amount) in ["gross", "fee", "net", "earned"]
        .into_iter()
        .zip(cases.totals)
    {
        assert_eq!(summary[key], amount);
    }
    let jobs = summary["items"].as_array().unwrap();
    assert_eq!(jobs.len(), 3);
    for (i, entry) in jobs.iter().enumerate() {
        assert_eq!(entry["id"], cases.jobs[i]);
        assert_eq!(entry["earned"], cases.earned[i]);
        assert_eq!(entry["assigned"], i < 2);
    }
    for (minimum, count) in [
        (0, 3),
        (18, 3),
        (19, 2),
        (20, 2),
        (21, 1),
        (38, 1),
        (39, 0),
        (1_000_000_000, 0),
    ] {
        let task = Search {
            opts: [128, 17, 1, 1, minimum],
            ..base
        };
        let rows = task.compare(&market, &fresh, &mut seen, false);
        let found: Vec<_> = rows
            .iter()
            .flat_map(|r| r["structuredContent"]["ids"].as_array().unwrap())
            .collect();
        assert_eq!(found.len(), count);
        for (key, id) in cases.jobs.iter().zip(found) {
            assert_eq!(id, key);
        }
    }
    let stream = Search {
        opts: [128, 1, 1, 1, 0],
        ..base
    };
    let pages = stream.compare(&market, &bulk, &mut seen, true);
    assert_eq!(pages.len(), 128);
    let first_page = &pages[0]["structuredContent"];
    assert_eq!(first_page["scanned"], 256);
    assert_eq!(first_page["ids"], json!([]));
    let mut unique = BTreeSet::new();
    for (i, page) in pages.iter().enumerate().skip(1) {
        let ids = &page["structuredContent"]["ids"];
        assert_eq!(ids, &json!([format!("{}{:03}", cases.labels[1], i - 1)]));
        assert!(unique.insert(ids[0].as_str().unwrap()));
    }
    assert_eq!(unique.len(), cases.scale[1]);
    for from in [1, 63, 126, 127] {
        let cursor = pages[from - 1]["structuredContent"]["next_cursor"]
            .as_str()
            .unwrap();
        let count = (128 - from).min(2);
        let task = Search {
            cursor,
            opts: [count as u64, 1 + from as u64, 1, 1, 0],
            ..base
        };
        let over = task.compare(&market, &bulk, &mut seen, false);
        assert_eq!(over, pages[from..from + count]);
    }
    let detail = Search {
        opts: [3, (1 << 53) - 3, 64, 0, 0],
        ..base
    }
    .compare(&market, &bulk, &mut seen, false);
    for (row, n) in detail.iter().zip([0, 64, 63]) {
        assert_eq!(
            row["structuredContent"]["items"].as_array().unwrap().len(),
            n
        );
    }
    assert_eq!(detail.len(), 3);
    let old: Value = serde_json::from_slice(super::super::DATA).unwrap();
    let legacy = old["ids"][0].as_str().unwrap();
    let payload = lines::to_hex(order[6].as_str().unwrap().as_bytes());
    let [pool, maker] = [1, cases.maker].map(|i| lab.actor(i));
    let archive = add(
        &market,
        &fresh,
        &format!("offer {legacy} {pool} 13 {maker} {other}\nprove {legacy} {maker} {payload}\n"),
    );
    let old_task = Search {
        source: legacy,
        ..base
    };
    let old_rows = old_task.compare(&market, &archive, &mut seen, false);
    let old_hits = old_rows[0]["structuredContent"]["items"]
        .as_array()
        .unwrap();
    assert_eq!(old_hits.len(), 1);
    assert_eq!(old_hits[0]["id"], cases.jobs[6]);
    let faults = rejects(&market, &bulk, base, legacy);
    let check = json!({"groups":seen.records.len(),"pages":seen.pages,"bytes":seen.bytes,"faults":faults,
                     "sha256":deals::hash(&serde_json::to_vec(&seen.records).unwrap())});
    assert_eq!(check, cases.expected);
    let deliveries = if mode >= 19 {
        Some(delivery::verify(
            &market,
            delivery::Inputs {
                data: &cases,
                fresh: &fresh,
                archive: &archive,
                bulk: &bulk,
                legacy,
                hits: jobs,
                pages: &pages,
            },
        ))
    } else {
        None
    };
    let reads = (mode == 20).then(|| {
        pages::verify(
            &market,
            deliveries.as_ref().unwrap(),
            &cases,
            &pages,
            legacy,
            &receipt,
        )
    });
    let (host, digest) = market.pinned.as_ref().unwrap();
    assert_eq!(&fingerprint(host), digest);
    assert_eq!(before, lab.stamp());
    let mut report = json!({"v":mode,"source":[lab.cases["reference"],env::var("WTN_INSPECT_PIN").unwrap(),public["source"]],
           "loaded":[before[0],before[2],digest,before[1]],"policy":deals::hash(POLICY),
           "checks":check,"metrics":seen.metrics,"external_evidence":0});
    if let Some(record) = deliveries {
        report["delivery"] = record.evidence;
    }
    if let Some(result) = reads {
        report["pages"] = result;
    }
    report
}
