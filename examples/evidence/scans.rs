use super::{
    Channel, file, holding_proof,
    host::*,
    judge::sha,
    score::{med, num},
};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    fmt::Write as _,
    io::{BufRead, Write},
    path::Path,
};

fn tokens(v: &Value) -> u64 {
    if v.is_object() {
        num(&v["free"]) + v["earned"].as_u64().unwrap_or(0)
    } else if v.is_null() {
        0
    } else {
        num(v)
    }
}
fn code(c: &mut Channel, s: &Value, n: usize) -> Value {
    let r = c.call(&json!([19, s["job"]]));
    assert!(r[0] == 19 && r[2] == n && r[3] == json!([]) && r[4] == 0);
    r[1].clone()
}

struct Pages {
    reader: Channel,
    seen: BTreeSet<String>,
    input: Vec<u8>,
    output: Vec<u8>,
}
impl Pages {
    fn new(path: &Path) -> Self {
        Self {
            reader: Channel::new(&mut wtn(path, "snapshot")),
            seen: BTreeSet::new(),
            input: vec![],
            output: vec![],
        }
    }
    fn next(&mut self, key: &str) -> Value {
        assert!(self.seen.insert(key.to_string()));
        let start = self.input.len();
        writeln!(self.input, "{key}").unwrap();
        self.reader.input.write_all(&self.input[start..]).unwrap();
        let begin = self.output.len();
        assert!(
            self.reader
                .output
                .read_until(b'\n', &mut self.output)
                .unwrap()
                > 0
        );
        decode(&self.output[begin..])
    }
    fn compare(
        self,
        path: &Path,
        target: &str,
        request: &Value,
        measure: bool,
    ) -> (usize, usize, String, Option<Value>) {
        self.reader.finish();
        let packet = line(request);
        let mut candidate = local(path, target);
        candidate.arg("0");
        check_bytes(&run(&mut candidate, &packet), &self.output);
        let count = self.seen.len();
        let metrics = measure.then(|| {
            let mut reference = wtn(path, "snapshot");
            let mut record = json!({"adaptive":[count,1,100,count>=100],"static":[1,1,100,false],
                "bytes":[self.input.len(),packet.len(),self.output.len()]});
            for (label, rss, samples) in [("ns", false, 5), ("rss", true, 3)] {
                let mut times = [vec![], vec![]];
                for round in 0..samples {
                    for i in [round % 2, 1 - round % 2] {
                        let (actual, value) = if i == 0 {
                            observe(&mut reference, &self.input, rss)
                        } else {
                            observe(&mut candidate, &packet, rss)
                        };
                        check_bytes(&actual, &self.output);
                        times[i].push(value);
                    }
                }
                let [a, b] = times.each_ref().map(|v| {
                    if rss {
                        med::<3>(v[..].try_into().unwrap())
                    } else {
                        med::<5>(v[..].try_into().unwrap())
                    }
                });
                record[label] = json!([a, b, 1000, a / b >= 1000]);
                record[format!("{label}_samples")] = json!(times);
            }
            record
        });
        (count, self.output.len(), sha(&self.output), metrics)
    }
}
fn cursor(rows: &mut Vec<Value>) -> Option<String> {
    let next = rows.last()?.get("more")?.as_str().unwrap().to_string();
    rows.pop();
    Some(next)
}
fn reject(root: &Path, target: &str, bytes: &[u8], tag: Option<u64>) {
    let out = pipe(local(root, target).arg("0"), bytes);
    assert!(!out.status.success() && out.stdout.is_empty());
    if let Some(t) = tag {
        let fault = decode(&out.stderr);
        assert!(fault[0] == -1 && fault[1] == t);
    }
}
pub(super) fn offers(c: &mut Channel) -> Value {
    let s = file("ecosystem/equivalence/offers.json");
    let program = code(c, &s, 5);
    let mut cases = vec![];
    let mut stats = None;
    for row in s["cases"].as_array().unwrap().iter().chain([&s["work"]]) {
        let [n, cap, floor]: [u64; 3] = serde_json::from_value(row.clone()).unwrap();
        let stage = Stage::new();
        let root = stage.dir("offers");
        let mut source = String::from("deposit p 40000000\ngrant p 4501\n");
        let mut entries = vec![];
        for i in 0..n {
            let reward = 2 + (i * 211 + 97) % 997;
            writeln!(source, "offer c{i} p {reward}").unwrap();
            entries.push((format!("c{i}"), reward));
        }
        entries.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        add(&root, source.as_bytes());
        let mut pages = Pages::new(&root);
        let mut key = String::from("offers");
        let mut seen = 0;
        for i in 1..=cap {
            let mut result = pages.next(&key);
            let rows = result.as_array_mut().unwrap();
            let next = cursor(rows);
            assert_eq!(rows.len(), (entries.len() - seen).min(50));
            for v in rows.iter() {
                assert_eq!(v["phase"], "offered");
                assert_eq!(v["claim"], entries[seen].0);
                assert_eq!(tokens(&v["reward"]), entries[seen].1);
                seen += 1;
            }
            assert_eq!(next.is_some(), seen < entries.len());
            let last = rows.last().map_or(0, |r| tokens(&r["reward"]));
            let advance = next.is_some() && i < cap && last >= floor;
            let args = [i + 1, cap, u64::from(next.is_some()), last, floor];
            assert_eq!(
                c.call(&json!([34, program, args, []]))[3],
                json!([1, [[5, advance]]])
            );
            if !advance {
                break;
            }
            key = next.unwrap();
        }
        let (calls, _, digest, report) = pages.compare(
            &root,
            "zyme-offers",
            &json!([1, program, cap, floor]),
            row == &s["work"],
        );
        if let Some(r) = report {
            stats = Some(r);
        }
        if n == 0 {
            for bad in [
                json!([1, program, 0, 0]),
                json!([1, program, 2049, 0]),
                json!([1, [10, 0, 48], 1, 0]),
                json!([1, [18, 48], 1, 0]),
                json!([1, program, 1, -1]),
            ] {
                reject(
                    &root,
                    "zyme-offers",
                    &serde_json::to_vec(&bad).unwrap(),
                    None,
                );
            }
        }
        check_bytes(&history(&root), source.as_bytes());
        cases.push(json!([n, calls, seen, digest]));
    }
    assert_eq!(s["expected"], json!(cases));
    json!({"cases":cases,"metrics":stats.unwrap(),"program":program})
}

fn bad_holdings(root: &Path, p: &Value) {
    let mut numeric = vec![10, 0];
    for slot in 1..8 {
        numeric.extend([10, slot, 32]);
    }
    numeric.extend([48, 10, 0, 48]);
    for (frame, tag) in [
        (json!([1, p, [112], 0, 9]), 4),
        (json!([1, p, [112], 2049, 9]), 4),
        (json!([1, p, [112], 1, -1]), 27),
        (json!([1, [18, 48], [112], 1, 1]), 26),
        (json!([1, [10, 0, 48], [112], 1, 1]), 26),
        (json!([1, [10, 0, 4, 48], [112], 1, 1]), 8),
        (json!([1, numeric, [112], 1, 1]), 26),
    ] {
        reject(
            root,
            "holdings",
            &serde_json::to_vec(&frame).unwrap(),
            Some(tag),
        );
    }
    let mut trailing = serde_json::to_vec(&json!([1, p, [112], 1, 9])).unwrap();
    trailing.extend(b"{}");
    reject(root, "holdings", &trailing, Some(27));
    for bytes in [
        vec![],
        vec![10],
        vec![35],
        vec![97, 32, 98],
        vec![255],
        vec![97; 101],
    ] {
        let data = serde_json::to_vec(&json!([1, p, bytes, 1, 9])).unwrap();
        let out = pipe(local(root, "holdings").arg("0"), &data);
        assert!(!out.status.success() && out.stdout.is_empty());
        assert_eq!(decode(&out.stderr), json!([-1, 27, 2]));
    }
}
fn setup(root: &Path, s: &Value, n: u64) -> (String, BTreeMap<String, Vec<String>>, u64) {
    let mut text = String::from(
        "deposit p 7000000\ngrant p 1503\ndeposit m 9000000\ngrant m 500\ndeposit n 4000000\ngrant n 800\ngrant \u{ac00} 500\njudge j\njudge k\n",
    );
    let mut ids: BTreeMap<String, Vec<String>> = s["actors"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| (v.as_str().unwrap().to_owned(), vec![]))
        .collect();
    for i in 0..n {
        let state = i % 8;
        let id = format!("c{i:05}");
        let amount = 3 + (i * 103 + 41) % 89;
        writeln!(
            text,
            "offer {id} p {amount}{}",
            if state == 0 { "" } else { " m" }
        )
        .unwrap();
        if state >= 2 {
            writeln!(text, "claim {id} m").unwrap();
        }
        if state == 2 {
            writeln!(text, "accept {id} p").unwrap();
            continue;
        }
        ids.get_mut("p").unwrap().push(id.clone());
        if state > 0 {
            ids.get_mut("m").unwrap().push(id.clone());
        }
        if state >= 4 {
            let by = if state % 2 == 0 { "p" } else { "n" };
            writeln!(text, "dispute {id} {by}").unwrap();
            if by == "n" {
                ids.get_mut(by).unwrap().push(id.clone());
            }
        }
        if state == 7 {
            writeln!(text, "refute {id} j").unwrap();
        }
    }
    text.push_str("day\n");
    add(root, text.as_bytes());
    let audit = decode(&snapshot(root, b"audit\n"));
    assert_eq!(audit["adds_up"], true);
    assert_eq!(
        audit["issued"],
        audit["places"]
            .as_object()
            .unwrap()
            .values()
            .map(num)
            .sum::<u64>()
    );
    (text, ids, num(&audit["places"]["held"]))
}
pub(super) fn holdings(c: &mut Channel) -> Value {
    let s = file("ecosystem/equivalence/holdings.json");
    let program = code(c, &s, 8);
    let proof = holding_proof::verify(c, &program, &s);
    let mut samples = vec![];
    let mut stats = None;
    for (n, policies, bench) in [
        (
            num(&s["sample_size"]),
            s["cases"].as_array().unwrap().as_slice(),
            false,
        ),
        (
            num(&s["work"][0]),
            std::slice::from_ref(&s["work"][1]),
            true,
        ),
    ] {
        let stage = Stage::new();
        let root = stage.dir("holdings");
        let (body, index, held) = setup(&root, &s, n);
        bad_holdings(&root, &program);
        for policy in policies {
            let actor = policy[0].as_str().unwrap();
            let cap = num(&policy[1]);
            let limit = num(&policy[2]);
            let ids = &index[actor];
            let mut pages = Pages::new(&root);
            let mut key = format!("balance {actor}");
            let mut gross = 0;
            let mut seen = 0;
            for i in 1..=cap {
                let mut result = pages.next(&key);
                assert_eq!(result["today"], 1);
                assert_eq!(result["who"], actor);
                let rows = result["held"].as_array_mut().unwrap();
                let next = cursor(rows);
                assert_eq!(rows.len(), (ids.len() - seen).min(50));
                for r in rows.iter() {
                    assert_eq!(r["claim"], ids[seen]);
                    seen += 1;
                }
                assert_eq!(next.is_some(), seen < ids.len());
                let [a, b, d] = ["reward", "bond", "stake"]
                    .map(|k| rows.iter().map(|r| tokens(&r[k])).sum::<u64>());
                let args = [i + 1, cap, u64::from(next.is_some()), limit, gross, a, b, d];
                gross += a + b + d;
                let advance = next.is_some() && i < cap && gross <= limit;
                assert_eq!(
                    c.call(&json!([34, program, args, []]))[3],
                    json!([1, [[0, gross], [5, advance]]])
                );
                if !advance {
                    break;
                }
                key = next.unwrap();
            }
            if actor == "p" && seen == ids.len() {
                assert_eq!(gross, held);
            }
            let packet = json!([1, program, actor.as_bytes(), cap, limit]);
            let (calls, bytes, digest, report) = pages.compare(&root, "holdings", &packet, bench);
            if let Some(r) = report {
                stats = Some(r);
            }
            samples.push(json!([actor, calls, seen, gross, bytes, digest]));
        }
        check_bytes(&history(&root), body.as_bytes());
    }
    assert_eq!(s["expected"], json!(samples));
    json!({"program":program,"samples":samples,"metrics":stats.unwrap(),"proof":proof})
}
