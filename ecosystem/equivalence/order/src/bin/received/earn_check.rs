use super::*;

const FORMAT: &[u8] = include_bytes!("../../../received.earn.json");
const DATA: &[u8] = include_bytes!("../../../received.earn.cases.json");
type Row = (u8, u64, Vec<u8>);

struct Batch<'a> {
    names: Vec<&'a str>,
    rows: Vec<Row>,
}

pub(super) fn packet(seed: &Seed, keys: &[(&[u8], bool)], rows: &[Row]) -> Vec<u8> {
    let mut bytes = [hash(FORMAT), hash(&seed[0]), hash(&seed[1])].concat();
    bytes.extend((rows.len() as u16).to_le_bytes());
    bytes.extend((keys.len() as u16).to_le_bytes());
    for (key, legacy) in keys {
        bytes.extend(((key.len() as u16) | (u16::from(*legacy) << 15)).to_le_bytes());
        bytes.extend(*key);
    }
    for (i, (op, cost, slots)) in rows.iter().enumerate() {
        bytes.extend(call(i).to_le_bytes());
        bytes.push(*op);
        bytes.extend(cost.to_le_bytes());
        bytes.extend((slots.len() as u16).to_le_bytes());
        bytes.extend(slots);
    }
    let mut bytes = wrap(&bytes);
    bytes[6] = 15;
    bytes
}

impl Batch<'_> {
    fn frame(&self, seed: &Seed) -> Vec<u8> {
        let keys: Vec<_> = self
            .names
            .iter()
            .map(|key| (key.as_bytes(), !key.is_ascii()))
            .collect();
        packet(seed, &keys, &self.rows)
    }

    fn mcp(&self, who: &str) -> Vec<u8> {
        rpc(self.rows.iter().enumerate().map(|(i, (op, cost, slots))| {
            let names: Vec<_> = slots
                .iter()
                .map(|&slot| self.names[slot as usize])
                .collect();
            match op {
                3 | 4 => (
                    call(i),
                    "earnings",
                    json!({"who":who,"ids":names,"cost":cost,"summary":*op==4}),
                ),
                5 => (call(i), "balances", json!({"people":names})),
                _ => panic!(),
            }
        }))
    }
}

#[derive(Default)]
struct Proof {
    calls: usize,
    bytes: usize,
    hashes: Vec<Value>,
}

impl Proof {
    fn compare(
        &mut self,
        market: &Market<'_>,
        seed: &Seed,
        role: usize,
        batch: &Batch<'_>,
    ) -> Vec<Value> {
        let who = market.lab.actor(role);
        let rpc = batch.mcp(who);
        let frame = batch.frame(seed);
        let dir = Root::new(seed);
        let out = held(
            &dir,
            &market.lab.program,
            &["3", &role.to_string(), "1"],
            &frame,
        );
        assert_eq!(&dir.read(), seed);
        for host in [&market.lab.wtn, market.linked] {
            let source = Root::new(seed);
            let raw = source.query(host, &[".", "mcp", "--as", who], &rpc);
            assert_eq!(body(&raw), out, "{role}");
            assert_eq!(&source.read(), seed);
        }
        if let Some((peer, _)) = &market.pinned {
            let source = Root::new(seed);
            let raw = held(
                &source,
                peer,
                &[".", "mcp", "--market-fds", "8", "9", "--as", who],
                &rpc,
            );
            assert_eq!(body(&raw), out);
            assert_eq!(&source.read(), seed);
        }
        let results = lines(&out);
        assert_eq!(results.len(), batch.rows.len());
        for (i, row) in results.iter().enumerate() {
            assert_eq!(row["id"], call(i));
            assert!(row.get("error").is_none());
        }
        self.calls += results.len();
        self.bytes += out.len();
        self.hashes
            .push(json!([role, deals::hash(&frame), deals::hash(&out)]));
        results.into_iter().map(|v| v["result"].clone()).collect()
    }
}

fn reject(market: &Market<'_>, cases: &Value, seed: &Seed, legacy: &str) -> usize {
    let mut count = 0;
    let mut fails = |bytes: &[u8], code: u32, i: usize| {
        let dir = Root::new(seed);
        let paths = NAMES.map(|name| dir.0.join(name));
        let result = pinned(
            &dir,
            paths.each_ref().map(|p| Some(p.as_path())),
            &market.lab.program,
            &["3", "3", "1"],
            bytes,
        );
        assert_eq!(result.status.code(), Some(1), "{count}");
        assert!(result.stdout.is_empty());
        assert_eq!(
            result.stderr,
            format!("[-1,{code},{i}]\n").as_bytes(),
            "{count}"
        );
        assert_eq!(&dir.read(), seed);
        count += 1;
    };
    let ok = (4, 0, vec![0]);
    let one = std::slice::from_ref(&ok);
    let plain = [("abc".as_bytes(), false)];
    let rejected: Vec<Vec<u8>> = serde_json::from_value(cases["rejected"].clone()).unwrap();
    for bytes in rejected {
        fails(&packet(seed, &[(&bytes, false)], one), 26, 0);
    }
    for (bytes, flag) in [
        (legacy.as_bytes(), false),
        (b"a".as_slice(), true),
        (&[0xea, 0xb0, 0x80], true),
        (&[], false),
    ] {
        fails(&packet(seed, &[(bytes, flag)], one), 26, 0);
    }
    fails(
        &packet(seed, &[(legacy.as_bytes(), true)], &[(5, 0, vec![0])]),
        26,
        0,
    );
    for (op, len) in [(3, 501), (5, 101)] {
        fails(
            &packet(seed, &[(&vec![b'Z'; len], false)], &[(op, 0, vec![0])]),
            26,
            0,
        );
    }
    for row in [
        (2, 0, vec![0]),
        (6, 0, vec![0]),
        (3, 256_000_000_001, vec![0]),
        (4, 0, vec![1]),
        (5, 1, vec![0]),
    ] {
        fails(&packet(seed, &plain, &[ok.clone(), row]), 26, 1);
    }
    for m in [0, 257] {
        fails(&packet(seed, &plain, &[(4, 0, vec![0; m])]), 4, 0);
    }
    fails(
        &packet(seed, &plain, &vec![(3, 0, vec![0; 256]); 33]),
        4,
        32,
    );
    fails(&packet(seed, &[plain[0], plain[0]], one), 26, 1);
    fails(&packet(seed, &[plain[0], (b"other", false)], one), 26, 1);
    for n in [0, 257] {
        fails(&packet(seed, &vec![plain[0]; n], one), 4, 0);
    }
    let original = packet(seed, &plain, one);
    for (pos, at) in [(12, 2), (44, 0), (76, 1)] {
        let mut wrong = original.clone();
        wrong[pos] ^= 1;
        fails(&wrong, 31, at);
    }
    let mut tail = wrap(&[&original[12..], &[0]].concat());
    tail[6] = 15;
    fails(&tail, 27, 1);
    let unbound = Root::new(seed);
    let (bad, _) = unbound.run(&market.lab.program, &["3", "3"], &original, false);
    assert_eq!(bad.status.code(), Some(1));
    assert!(bad.stdout.is_empty());
    assert_eq!(bad.stderr, b"[-1,18,0]\n");
    assert_eq!(&unbound.read(), seed);
    count + 1
}

pub(super) fn check(
    run: &Run<'_>,
    market: &Market<'_>,
    history: &[Seed; 5],
    mixed: &Seed,
) -> Value {
    let cases: Value = serde_json::from_slice(DATA).unwrap();
    let format: Value = serde_json::from_slice(FORMAT).unwrap();
    assert_eq!(cases["policy"], format["name_policy"]);
    assert_eq!(cases["normalization"], format["normalization"]);
    let who = run.lab.actor(3);
    let buyer = run.lab.actor(2);
    let first = run.lab.host["order"][0].as_str().unwrap();
    let [(second, _), (third, _)] = &market.cases.again;
    let job_ids = vec![
        first,
        second.as_str(),
        third.as_str(),
        run.receipt,
        "missing",
    ];
    let mut proof = Proof::default();
    let costs: [u64; 4] = serde_json::from_value(cases["cost"].clone()).unwrap();
    for (i, seed) in history.iter().enumerate() {
        let mut rows: Vec<_> = costs
            .into_iter()
            .enumerate()
            .map(|(j, cost)| (3 + (j % 2) as u8, cost, vec![0, 1, 2, 3, 4]))
            .collect();
        rows.push((3, 0, vec![0, 2, 0]));
        rows.push((5, 0, vec![5, 6, 5]));
        let mut names = job_ids.clone();
        names.extend([buyer, who]);
        let batch = Batch { names, rows };
        for actor in market.cases.roles {
            let replies = proof.compare(market, seed, actor, &batch);
            let [payment, income, _] = market.cases.states[i];
            for (row, cost) in replies.iter().zip(costs) {
                let outcome = &row["structuredContent"];
                let earned = if actor == 3 { income } else { 0 };
                assert_eq!(outcome["earned"], earned);
                assert_eq!(outcome["margin"], earned as i64 - cost as i64);
                assert_eq!(outcome["free"], 0);
            }
            assert_eq!(replies[1]["structuredContent"]["counts"]["transfer"], 1);
            assert_eq!(replies[4]["isError"], true);
            let people = &replies[5]["structuredContent"]["accounts"];
            assert_eq!(people[buyer]["earned"], payment);
            assert_eq!(people[who]["earned"], income);
        }
    }
    let legacy = run.cases.ids[0].as_str();
    let old = Batch {
        names: vec![legacy, run.receipt, "absent"],
        rows: vec![
            (3, 21, vec![2, 0, 1]),
            (4, 22, vec![0, 1]),
            (3, 0, vec![0, 0]),
        ],
    };
    let replay = proof.compare(market, mixed, 3, &old);
    let ledger = &replay[0]["structuredContent"];
    assert_eq!(ledger["ids_by_status"]["paid"][0], legacy);
    assert_eq!(ledger["earned"], 21);
    assert_eq!(ledger["free"], 17);
    assert_eq!(ledger["net"], 38);
    assert_eq!(ledger["margin"], 0);
    assert_eq!(replay[1]["structuredContent"]["margin"], -1);
    assert_eq!(replay[2]["isError"], true);
    let mut names = cases["ascii"]
        .as_array()
        .unwrap()
        .iter()
        .map(|id| id.as_str().unwrap())
        .collect::<Vec<_>>();
    let long = "x".repeat(500);
    let account = "a".repeat(100);
    names.extend([long.as_str(), account.as_str()]);
    let allowed = Batch {
        names,
        rows: vec![(3, 1, vec![0, 1, 2, 3]), (5, 0, vec![0, 1, 2, 4])],
    };
    let ascii = proof.compare(market, &history[0], 3, &allowed);
    assert!(ascii.iter().all(|v| v.get("isError").is_none()));
    let range = (0..256).map(|i| format!("a{i}")).collect::<Vec<_>>();
    let max = Batch {
        names: range.iter().map(String::as_str).collect(),
        rows: vec![(4, 0, (0..=255).collect())],
    };
    let reply = proof.compare(market, &history[0], 3, &max);
    assert_eq!(reply[0]["structuredContent"]["counts"]["missing"], 256);
    let [count, actor, op]: [usize; 3] = serde_json::from_value(cases["bench"].clone()).unwrap();
    let cost_profile = Batch {
        names: job_ids,
        rows: (0..count)
            .map(|i| (op as u8, i as u64, vec![0, 1, 2, 3, 4]))
            .collect(),
    };
    let seed = &history[4];
    let prior = proof.bytes;
    let series = proof.compare(market, seed, actor, &cost_profile);
    for (cost, entry) in series.iter().enumerate() {
        assert_eq!(entry["structuredContent"]["margin"], 114 - cost as i64);
    }
    let profile = cost_check::check(market, seed, &cost_profile.names);
    let edge = edge_check::check(market, history, mixed, &cost_profile.names, legacy);
    let measure = json!([
        cost_profile.mcp(who).len(),
        cost_profile.frame(seed).len(),
        proof.bytes - prior,
        count,
        1
    ]);
    let faults = reject(market, &cases, mixed, legacy);
    let record = json!({"bytes":proof.bytes,"rows":proof.calls,"groups":proof.hashes.len(),
        "faults":faults,"sha256":deals::hash(&serde_json::to_vec(&proof.hashes).unwrap())});
    assert_eq!(record, cases["expected"]);
    json!({"profile":profile,"edge":edge,"checks":record,"sha256":deals::hash(FORMAT),"measure":measure})
}
