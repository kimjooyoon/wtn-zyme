use super::{
    Channel,
    disk::{Rows, Samples, split, text},
    file,
    host::*,
    judge::choose,
};
use serde_json::{Value, json};
use std::{fmt::Write, path::Path};

struct Account {
    actor: u64,
    free: u64,
    earned: u64,
    bonds: Vec<[u64; 3]>,
}
struct Case {
    rows: Rows,
    accounts: Vec<Account>,
    pages: Vec<Vec<u64>>,
}

impl Case {
    fn new(actors: &[u64], counts: &[usize], seed: u64) -> Self {
        assert_eq!(actors.len(), counts.len());
        let mut rows = Rows::new();
        let mut accounts = vec![];
        for (i, &a) in actors.iter().enumerate() {
            let f = [0, 3, 800000, 159, 200][i % 5];
            if f > 0 {
                rows.push([3, a, 0, f]);
            }
            rows.push([2, a, 0, 1000000]);
            accounts.push(Account {
                actor: a,
                free: f,
                earned: 1000000,
                bonds: vec![],
            });
        }
        let mut pos = 0;
        for round in 0..*counts.iter().max().unwrap() {
            for (a, &n) in accounts.iter_mut().zip(counts) {
                if round >= n {
                    continue;
                }
                let id = (pos * 40503 + seed) % 65536;
                let value = 2 + (pos * 31 + round as u64) % 47;
                pos += 1;
                let free = value.min(a.free);
                a.free -= free;
                a.earned -= value - free;
                a.bonds.push([id, free, value - free]);
                rows.push([5, a.actor, id, value]);
            }
        }
        let mut pages = vec![];
        for a in &mut accounts {
            if a.bonds.len() >= 128 {
                for (i, [id, f, e]) in std::mem::take(&mut a.bonds).into_iter().enumerate() {
                    if i % 5 == 0 {
                        rows.push([6, a.actor, id, 0]);
                        a.free += f;
                        a.earned += e;
                    } else {
                        a.bonds.push([id, f, e]);
                    }
                }
            }
            a.bonds.sort_by_cached_key(|b| b[0].to_string());
            pages.push(vec![a.actor]);
            for k in (50..a.bonds.len()).step_by(50) {
                pages.push(vec![a.actor, a.bonds[k][0]]);
            }
        }
        Self {
            rows,
            accounts,
            pages,
        }
    }
    fn setup(&self, p: &Path) -> Vec<u8> {
        let body = text(&self.rows);
        add(p, &body);
        check_bytes(&history(p), &body);
        body
    }
    fn ask(&self, c: &mut Channel, queries: &[Vec<u64>]) -> (Vec<u8>, Vec<u8>) {
        let mut request = String::new();
        let mut records = vec![];
        let mut output = Vec::new();
        for q in queries {
            let who = q[0];
            write!(request, "balance a{who}").unwrap();
            if q.len() == 2 {
                write!(request, " c{}", q[1]).unwrap();
            }
            request.push('\n');
            let start = q.get(1).copied().unwrap_or(0).to_string();
            let (free, earned, bonds) = self
                .accounts
                .iter()
                .find(|v| v.actor == who)
                .map(|a| (a.free, a.earned, a.bonds.as_slice()))
                .unwrap_or((0, 0, &[]));
            let range = &bonds[bonds.partition_point(|b| b[0].to_string() < start)..];
            let items = &range[..range.len().min(50)];
            let more = range.get(50).map(|r| r[0]);
            records.push(json!([free, earned, more, items]));
            let mut held = vec![];
            for &[id, f, e] in items {
                let reward = if f == 0 {
                    json!(e)
                } else {
                    json!({"earned":(e>0).then_some(e),"free":f})
                };
                held.push(json!({"amount":null,"bond":null,"by":"","claim":format!("c{id}"),"due_on_day":null,"payer":format!("a{who}"),"phase":"offered","reward":reward,"stake":null}));
            }
            if let Some(id) = more {
                held.push(json!({"more":format!("balance a{who} c{id}")}));
            }
            output.extend(line(&json!({"can_withdraw":(free>0).then_some(earned),"has":free+earned,"held":held,"today":0,"who":format!("a{who}")})));
        }
        let expected = serde_json::to_vec(&records).unwrap();
        for ask in [
            json!([57, self.rows, queries]),
            json!([57, file("bridge/program.json"), split(&self.rows), queries]),
        ] {
            let response = c.call(&ask);
            assert_eq!(response[0], 57);
            check_bytes(&serde_json::to_vec(&response[1]).unwrap(), &expected);
        }
        (request.into_bytes(), output)
    }
}
fn compare(root: &Path, q: &[u8]) -> Vec<u8> {
    let answer = snapshot(root, q);
    for n in [71, 73] {
        check_bytes(&run(&mut bridge(root, n, false), q), &answer);
    }
    answer
}
pub(super) fn check(c: &mut Channel) -> Value {
    let case = Case::new(
        &[0, 64, 128, 129, 1, 63, 65535, 2, 7, 10],
        &[0, 1, 49, 50, 51, 100, 101, 127, 257, 208],
        65535,
    );
    let stage = Stage::new();
    let root = stage.dir("ledger");
    let mut first = case.setup(&root);
    let mut queries = case.pages.clone();
    for a in &case.accounts {
        let x = a.actor;
        queries.extend([
            vec![x],
            vec![x, 0],
            vec![x, 65535],
            vec![x, 10],
            vec![x, 1],
            vec![x],
        ]);
        for i in [0, 1, 48, 49, 50, 51, 99, 100, a.bonds.len().wrapping_sub(1)] {
            if let Some(r) = a.bonds.get(i) {
                queries.push(vec![x, r[0]]);
            }
        }
    }
    queries.extend([
        vec![31],
        vec![65535],
        vec![63],
        vec![65535],
        vec![2, 2],
        vec![2, 10],
        vec![2, 2],
    ]);
    let (request, answer) = case.ask(c, &queries);
    check_bytes(&compare(&root, &request), &answer);
    let mut rejected = 0;
    for mode in [71, 73] {
        for bad in [
            " c00", " c65536", " c", " a1", " c1 ", " c1 c2", " #", " -1",
        ] {
            let bytes = [&request[..], format!("balance a1{bad}\n").as_bytes()].concat();
            let out = pipe(&mut bridge(&root, mode, false), &bytes);
            assert!(out.status.code() == Some(1) && out.stdout.is_empty());
            assert_eq!(decode(&out.stderr), json!([-1, 27, queries.len()]));
            rejected += 1;
        }
    }
    check_bytes(&history(&root), &first);
    add(&root, b"season\n");
    first.extend(b"season\n");
    let after = compare(&root, &request);
    assert!(after != answer);
    check_bytes(&history(&root), &first);
    for (bad, tag) in [
        (json!([57, [[0, 0, 0, 0]], [[0]]]), 27),
        (json!([57, [[4, 0, 0, 1]], [[0]]]), 7),
        (json!([57, [], []]), 4),
        (json!([57, [], [[1, 65536]]]), 27),
        (json!([57, [], [[0, 0, 0]]]), 27),
        (json!([57, case.rows, vec![[2]; 1311]]), 4),
    ] {
        let result = c.call(&bad);
        assert!(result[0] == -1 && result[1] == tag);
        rejected += 1;
    }
    json!([
        case.rows.len(),
        queries.len(),
        case.pages.len(),
        case.accounts.iter().map(|a| a.bonds.len()).sum::<usize>(),
        rejected,
        digest(&[&request, &answer, &after])
    ])
}
pub(super) fn bench(c: &mut Channel) -> Value {
    let sample = Case::new(&(0..16).collect::<Vec<_>>(), &[256; 16], 87);
    let asks: Vec<_> = (0..384)
        .map(|i| sample.pages[(i * 31) % sample.pages.len()].clone())
        .collect();
    let (request, answer) = sample.ask(c, &asks);
    let stage = Stage::new();
    let root = stage.dir("train");
    let history_bytes = sample.setup(&root);
    check_bytes(&compare(&root, &request), &answer);
    let mut metrics = Samples::default();
    let mut jobs = [
        ("wtn.snapshot", wtn(&root, "snapshot")),
        ("bridge.71", bridge(&root, 71, false)),
        ("bridge.73", bridge(&root, 73, false)),
    ];
    for _ in 0..5 {
        for rss in [false, true] {
            for (name, cmd) in &mut jobs {
                check_bytes(&metrics.measure(name, cmd, &request, rss), &answer);
            }
            jobs.reverse();
        }
        jobs.rotate_left(1);
        check_bytes(&history(&root), &history_bytes);
    }
    let mut result = metrics.result(false);
    result["train"] = json!([
        sample.rows.len(),
        asks.len(),
        digest(&[&history_bytes, &request, &answer])
    ]);
    let route = choose(c, &result, 71);
    let other = Case::new(
        &[65535, 63, 0, 64, 128, 2049],
        &[0, 1, 50, 51, 109, 711],
        65535,
    );
    let mut queries = other.pages.clone();
    queries.extend([
        vec![128, 0],
        vec![2049, 4],
        vec![65535, 65535],
        vec![64, 1],
        vec![64, 11],
    ]);
    let (req, expect) = other.ask(c, &queries);
    let path = stage.dir("holdout");
    let data = other.setup(&path);
    check_bytes(&snapshot(&path, &req), &expect);
    check_bytes(
        &run(&mut bridge(&path, route[0].as_u64().unwrap(), false), &req),
        &expect,
    );
    check_bytes(&history(&path), &data);
    result["holdout"] = json!([
        other.rows.len(),
        queries.len(),
        digest(&[&data, &req, &expect])
    ]);
    result["route"] = route;
    result
}
