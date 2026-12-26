use super::{
    Channel, file,
    score::{array, med, num, verify},
};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{collections::BTreeSet, fs, path::Path};

pub(super) fn sha(bytes: &[u8]) -> String {
    hex::encode(Sha256::digest(bytes))
}

fn mid<const N: usize>(v: &Value) -> u64 {
    let xs = array(v, N);
    med::<N>(std::array::from_fn(|i| num(&xs[i])))
}

fn sample(raw: &Value, key: &str, metric: usize) -> u64 {
    let (name, summary) = if metric == 1 {
        ("samples_ns", "cold_ns")
    } else {
        ("samples_rss", "peak_rss_bytes")
    };
    let value = mid::<5>(&raw[name][key]);
    if raw.get("n").is_some() {
        assert_eq!(raw[summary][key], value);
    }
    value
}

pub(super) fn combined(raw: &Value) -> Value {
    let pair = |key: &str, add: bool| -> [u64; 5] {
        let [write, read] = ["wtn.add", "wtn.snapshot"].map(|k| array(&raw[key][k], 5));
        std::array::from_fn(|i| {
            let (a, b) = (num(&write[i]), num(&read[i]));
            assert!(a > 0 && b > 0);
            if add {
                a.checked_add(b).unwrap()
            } else {
                a.max(b)
            }
        })
    };
    let times = pair("samples_ns", true);
    let peaks = pair("samples_rss", false);
    json!([times, peaks, [med(times), med(peaks)]])
}

pub(super) fn choose(c: &mut Channel, raw: &Value, base: u64) -> Value {
    assert_eq!(raw["repeats"], 5);
    let code = &c.call(&json!([19, file("ci/5.json")]))[1];
    let [a, b, x, y] = [base, base + 2]
        .map(|i| {
            let key = format!("bridge.{i}");
            [sample(raw, &key, 1), sample(raw, &key, 4)]
        })
        .as_flattened()
        .try_into()
        .unwrap();
    let selected =
        base + 2 * u64::from(u128::from(a) * u128::from(b) >= u128::from(x) * u128::from(y));
    let trace = c.call(&json!([34, code, [a, b, x, y, base], []]));
    assert_eq!(trace[3], json!([1, [[0, selected]]]));
    json!([selected, [a, b, x, y], trace])
}

struct Book<'a> {
    c: &'a mut Channel,
    gate: Value,
    rows: Vec<Value>,
}
impl Book<'_> {
    fn assess(&mut self, work: u64, metric: usize, a: u64, b: u64) {
        assert!(a > 0 && b > 0);
        let target = if metric == 5 { 100 } else { 1000 };
        let trace = self.c.call(&json!([34, self.gate, [a, b, target], []]));
        let achieved = a / b >= target;
        assert_eq!(trace[3], json!([1, [[5, achieved]]]));
        self.rows
            .push(json!([work, metric, a, b, target, achieved, trace]));
    }
    fn disk(&mut self, s: &Value, check: &Value, r: &Value) {
        let w = &s["receipt_witness"];
        assert_eq!(r["n"], 4096);
        assert_eq!(r["bytes"], s["matched"]["witness"][0][0][0]);
        assert_eq!(r["tape"], w["tape"]);
        assert_eq!(check["tape"], w["tape_check"]);
        assert_eq!(check["matched"], s["matched"]["expected"]);
        assert_eq!(r["matched"], s["matched"]["witness"]);
        let view = &r["commit_view"];
        assert_eq!(check["commit_view"], s["commit_view"]["checks"]);
        assert_eq!(view["baseline"], combined(r));
        assert_eq!(view["route"], choose(self.c, r, 74));
        for proof in array(&view["train"], 2) {
            assert_eq!(*proof, r["matched"][0]);
        }
        assert_eq!(view["holdout"], json!([view["route"][0], r["matched"][1]]));
        for (work, mode) in [(31, "bridge.74"), (32, "bridge.76")] {
            for (i, m) in [1, 4].into_iter().enumerate() {
                self.assess(work, m, num(&view["baseline"][2][i]), sample(r, mode, m));
            }
        }
        let append = &r["append"];
        assert_eq!(append["witness"], s["append"]["witness"]);
        assert_eq!(append["baseline"], combined(append));
        assert_eq!(
            append["route"],
            json!([70, 71, 74].map(|m| choose(self.c, append, m)))
        );
        assert_eq!(append["holdout"], json!([append["route"][2][0], 19]));
        for (work, mode) in [(33, "bridge.74"), (34, "bridge.76")] {
            for (i, m) in [1, 4].into_iter().enumerate() {
                self.assess(
                    work,
                    m,
                    num(&append["baseline"][2][i]),
                    sample(append, mode, m),
                );
            }
        }
        let h = array(&r["holdout"], 4);
        assert_eq!(h[..2], array(&s["persistent"]["holdout"], 2)[..]);
        assert_eq!(h[2], r["matched"][1][0][1]);
        assert_eq!(h[3], w["balance"]);
        let held = &r["held"];
        assert_eq!(check["held"], s["held"]["check"]);
        for f in ["train", "holdout"] {
            assert_eq!(held[f], s["held"][f]);
        }
        assert_eq!(held["route"], choose(self.c, held, 71));
        assert_eq!(
            r["route"],
            json!([4, 5, 70, 71].map(|m| choose(self.c, r, m)))
        );
        for m in [1, 4] {
            for (work, mode) in [(25, "bridge.71"), (26, "bridge.73")] {
                self.assess(
                    work,
                    m,
                    sample(held, "wtn.snapshot", m),
                    sample(held, mode, m),
                );
            }
        }
        for (work, mode) in [
            (2, "3.kernel"),
            (3, "0"),
            (5, "4"),
            (6, "5"),
            (7, "6"),
            (8, "7"),
            (19, "69.3"),
            (20, "69.0"),
            (21, "70"),
            (22, "71"),
            (23, "72"),
            (24, "73"),
        ] {
            let base = if matches!(work, 2 | 5 | 7 | 19 | 21 | 23) {
                "wtn.add"
            } else {
                "wtn.snapshot"
            };
            for m in [1, 4] {
                self.assess(
                    work,
                    m,
                    sample(r, base, m),
                    sample(r, &format!("bridge.{mode}"), m),
                );
            }
        }
    }
    fn scan(&mut self, s: &Value, index: usize, scan: &Value) {
        let (work, name, field, pages) = if index == 0 {
            (15, "offers", "cases", 105)
        } else {
            (17, "holdings", "samples", 110)
        };
        let spec = file(s[name].as_str().unwrap());
        assert_eq!(scan[field], spec["expected"]);
        let plan = self.c.call(&json!([19, spec["job"]]));
        assert_eq!(plan[0], 19);
        assert_eq!(scan["program"], plan[1]);
        let m = &scan["metrics"];
        assert_eq!(m["bytes"], s["receipt_witness"]["scan_bytes"][index]);
        for (k, metric) in [("ns", 1), ("rss", 4)] {
            let samples = array(&m[format!("{k}_samples")], 2);
            let [a, b] = [0, 1].map(|i| {
                if metric == 1 {
                    mid::<5>(&samples[i])
                } else {
                    mid::<3>(&samples[i])
                }
            });
            assert_eq!(m[k], json!([a, b, 1000, a / b >= 1000]));
            self.assess(work, metric, a, b);
        }
        assert_eq!(m["adaptive"], json!([pages, 1, 100, true]));
        assert_eq!(m["static"], json!([1, 1, 100, false]));
        self.assess(work, 5, pages, 1);
        self.assess(work + 1, 5, 1, 1);
    }
    fn floor(&mut self, bytes: &[u8], s: &Value) -> Value {
        let cpu: Value = serde_json::from_slice(bytes).unwrap();
        assert_eq!(array(&cpu, 7)[0], 1);
        assert!(matches!(
            cpu[1].as_str(),
            Some("aarch64-apple-darwin" | "aarch64-unknown-linux-gnu")
        ));
        let page = num(&cpu[6]);
        assert!(matches!(page, 4096 | 16384 | 65536));
        let query = self.c.call(&s["rss_floor"]["find"]);
        let info = &query[1]["data"];
        assert_eq!(info[0][1], "rss_floor");
        let link = &info[1]["link"];
        assert_eq!(link, &json!([19, file("ci/7.json")]));
        let plan = self.c.call(link);
        assert_eq!(plan[0], 19);
        let mut rows = vec![];
        for r in self.rows.iter().filter(|r| r[1] == 4) {
            let [a, b, t] = [2, 3, 4].map(|i| num(&r[i]));
            assert!(a >= page && b >= page && a % page == 0 && b % page == 0);
            let trace = self.c.call(&json!([34, plan[1], [a, page, t], []]));
            let fits = a / t >= page;
            assert_eq!(trace[3], json!([1, [[0, a / t], [0, a / page], [5, fits]]]));
            assert_eq!(fits, a / page >= t);
            assert!(fits || r[5] == false);
            rows.push(json!([r[0], a / t, a / page, fits]));
        }
        json!([page, sha(bytes), plan[1], rows])
    }
}

pub(super) fn run(c: &mut Channel, dir: &str) -> Value {
    let spec = file("perf/protocol.json");
    let gate = c.call(&json!([19, file("ci/4.json")]))[1].clone();
    let mut book = Book {
        c,
        gate,
        rows: Vec::with_capacity(117),
    };
    let mut digests = vec![];
    let mut read = |n| {
        let bytes = fs::read(Path::new(dir).join(format!("{n}.json"))).unwrap();
        digests.push(sha(&bytes));
        bytes
    };
    fn decode(b: &[u8]) -> Value {
        serde_json::from_slice(b).unwrap()
    }
    let check = decode(&read(7));
    let raw = decode(&read(8));
    book.disk(&spec, &check, &raw);
    let view = book.c.call(&json!([62, 10, check, raw]));
    assert_eq!(view[0], 62);
    assert_eq!(view[1][0][2], raw["commit_view"]["route"][0]);
    let peaks = book.c.call(&json!([62, 10, check, raw, 1]));
    assert_eq!(peaks[0], 62);
    assert_eq!(peaks[1][0], 567);
    assert_eq!(peaks[1][2], view[1][0][2]);
    assert_eq!(peaks[1][3], view[1][3][0]);
    assert!(peaks[1][1] == 0 || peaks[1][1] == view[1][0][1]);
    let append = book.c.call(&json!([62, 10, check, raw, 2]));
    assert_eq!(append[0], 62);
    let a = &append[1];
    assert_eq!(a[0][0], 572);
    assert_eq!(a[0][2], raw["append"]["route"][2][0]);
    assert_eq!(a[0][1], a[6][1]);
    assert_eq!(a[6][0], 567);
    for row in [&a[1], &a[2]] {
        let score = book
            .rows
            .iter()
            .find(|r| r[0] == row[0] && r[1] == row[1])
            .unwrap();
        assert_eq!(row[2][0], score[2]);
        assert_eq!(row[2][1], score[3]);
        assert_eq!(row[2][4] == 1, score[5] == true);
    }
    let isolated = book.c.call(&json!([62, 10, check, raw, 3]));
    let writes = book.c.call(&json!([62, 10, check, raw, 4]));
    assert_eq!(writes[0], 62);
    assert_eq!(writes[1][0], 579);
    assert_eq!(writes[1][1][2], spec["series"]["witness"][0]);
    assert_eq!(writes[1][2][0], spec["series"]["witness"][3]);
    assert_eq!(isolated[0], 62);
    assert_eq!(isolated[1][0], 575);
    assert_eq!(check["view_bin"], spec["view_bin"]["checks"]);
    for (i, case) in [&raw, &raw["append"]].into_iter().enumerate() {
        let work = 35 + i as u64;
        let chosen = &isolated[1][i + 1];
        assert_eq!(chosen[0], work);
        assert!(chosen[1] == 0 || chosen[1] == 76);
        let reference = combined(case);
        for (j, metric) in [1, 4].into_iter().enumerate() {
            let before = num(&reference[2][j]);
            let after = sample(case, "view.76", metric);
            book.assess(work, metric, before, after);
            assert_eq!(chosen[3][0][j][0], before);
            assert_eq!(chosen[3][0][j][1], after);
            assert_eq!(chosen[3][0][j][4] == 1, before / after >= 1000);
        }
    }
    let program = book.c.call(&json!([62, 10, check, raw, 6]));
    assert_eq!(program[0], 62);
    assert_eq!(program[1][0], 594);
    for (i, case) in [&raw, &raw["append"], &raw["program_full"]]
        .into_iter()
        .enumerate()
    {
        let work = 37 + i as u64;
        let decision = &program[1][i + 1];
        assert_eq!(decision[0], work);
        assert!(decision[1] == 0 || decision[1] == 78);
        let reference = combined(case);
        for (j, metric) in [1, 4].into_iter().enumerate() {
            let before = num(&reference[2][j]);
            let after = sample(case, "program.78", metric);
            assert_eq!(
                decision[3].as_array().unwrap().last().unwrap()[j][0],
                sample(case, "prior.78", metric)
            );
            book.assess(work, metric, before, after);
            assert_eq!(decision[3][0][j][0], before);
            assert_eq!(decision[3][0][j][1], after);
            assert_eq!(decision[3][0][j][4] == 1, before / after >= 1000);
            if i == 2 {
                book.assess(40, metric, before, sample(case, "view.76", metric));
            }
        }
    }
    let (rows, plans) = verify(book.c, &read(9), &spec, &book.gate);
    book.rows.extend(rows);
    let feedback = decode(&read(10));
    assert_eq!(feedback, spec["receipt_witness"]["feedback"]);
    book.assess(4, 5, num(&feedback[1]), num(&feedback[2]));
    assert_eq!(decode(&read(11)), spec["receipt_witness"]["stream"]);
    let activation = decode(&read(14));
    let [pin, frame, revision, steps, issued, audit] = array(&activation, 6) else {
        unreachable!()
    };
    assert_eq!(frame[0], 49);
    assert_eq!(*pin, sha(&serde_json::to_vec(frame).unwrap()));
    let _: [u8; 32] = serde_json::from_value(revision.clone()).unwrap();
    assert!(
        *steps == 1024
            && *issued == 24864
            && audit["issued"] == *issued
            && audit["adds_up"] == true
    );
    let eq = decode(&read(16));
    assert_eq!(eq["events"], 19);
    assert_eq!(eq["forms"][1], 28);
    for (i, bound) in [41, 32, 82, 1253].into_iter().enumerate() {
        assert!(num(&eq["totals"][i]) >= bound);
    }
    let history = decode(&read(17));
    assert_eq!(history["phases"], 11);
    let expected = file("ecosystem/equivalence/boundaries.json");
    for (r, first) in
        array(&history["runs"], 3)
            .iter()
            .zip([[17, 442, 45, 4], [45, 1170, 45, 0], [1, 26, 45, 0]])
    {
        let row = array(r, 6);
        assert_eq!(json!(row[..4]), json!(first));
        assert_eq!(json!(row[4..]), expected["expected"]);
    }
    let holdings = decode(&read(18));
    let proofs: BTreeSet<_> = array(&holdings["proof"], 3)
        .iter()
        .map(|x| hex::decode(x.as_str().unwrap()).unwrap())
        .collect();
    assert!(proofs.len() == 3 && proofs.iter().all(|v| v.len() == 32));
    book.scan(&spec, 0, &eq["offers"]);
    book.scan(&spec, 1, &holdings);
    let keys: BTreeSet<_> = book.rows.iter().map(|r| (num(&r[0]), num(&r[1]))).collect();
    assert_eq!(keys.len(), 117);
    assert_eq!(book.rows.len(), 117);
    assert_eq!(
        keys.iter().map(|k| k.0).collect::<BTreeSet<_>>(),
        (0..spec["work"].as_array().unwrap().len() as u64).collect()
    );
    let floor = book.floor(&fs::read(Path::new(dir).join("21.json")).unwrap(), &spec);
    json!([
        5,
        book.rows.iter().all(|r| r[5] == true),
        digests,
        book.rows,
        plans,
        raw["route"],
        pin,
        floor,
        view[1],
        peaks[1],
        append[1],
        isolated[1],
        writes[1],
        program[1]
    ])
}
