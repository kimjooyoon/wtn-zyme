use super::{
    Channel, file,
    host::*,
    judge::{choose, sha},
    score::{med, num},
};
use serde_json::{Value, json};
use std::{collections::BTreeMap, fmt::Write, fs, path::PathBuf, process::Command};

pub type Rows = Vec<[u64; 4]>;
pub fn split(events: &Rows) -> Vec<[u64; 5]> {
    events
        .iter()
        .map(|&[op, a, id, n]| [op, a, id, n / 2, n - n / 2])
        .collect()
}
pub fn text(rows: &Rows) -> Vec<u8> {
    let mut buf = String::new();
    for &[op, a, id, n] in rows {
        match op {
            0 => writeln!(buf, "balance a{a}"),
            2 => writeln!(buf, "deposit a{a} {n}"),
            3 => writeln!(buf, "grant a{a} {n}"),
            4 => writeln!(buf, "withdraw a{a} {n}"),
            5 => writeln!(buf, "offer c{id} a{a} {n}"),
            6 => writeln!(buf, "cancel c{id} a{a}"),
            7 => writeln!(buf, "pay a{a} a{id} {n}"),
            _ => unreachable!(),
        }
        .unwrap();
    }
    buf.into_bytes()
}
pub(super) fn workload(n: u64) -> Rows {
    (0..n)
        .map(|i| {
            let t = i / 6;
            let a = t % 64;
            [
                [2, a, 0, 100],
                [3, a, 0, 3],
                [5, a, t, 50],
                [6, a, t, 0],
                [7, a, (a + 1) % 64, 21],
                [4, a, 0, 10],
            ][i as usize % 6]
        })
        .collect()
}
fn purse(v: &Value) -> [u64; 2] {
    let total = num(&v["has"]);
    let earned = v["can_withdraw"].as_u64().unwrap_or(total);
    [total - earned, earned]
}
fn block(rows: &Rows, code: &[u8]) -> Vec<u8> {
    let mut data = empty();
    data.extend((rows.len() as u32).to_le_bytes());
    data.extend((code.len() as u16).to_le_bytes());
    data.extend(code);
    for row in split(rows) {
        data.extend(row.into_iter().flat_map(u64::to_le_bytes));
    }
    data
}
fn ids(rows: &Rows) -> Vec<u8> {
    let mut data = (rows.len() as u32).to_le_bytes().to_vec();
    for r in rows {
        data.extend((r[1] as u16).to_le_bytes());
    }
    data
}
pub fn tape(rows: &[[u64; 4]], mask: u16) -> Vec<u8> {
    let mut data = mask.to_le_bytes().to_vec();
    for &[op, a, id, n] in rows {
        data.push(op.try_into().unwrap());
        data.extend(u16::try_from(a).unwrap().to_le_bytes());
        data.extend(u16::try_from(id).unwrap().to_le_bytes());
        data.extend(u32::try_from(n).unwrap().to_le_bytes());
    }
    data
}
pub fn packed(data: &[u8]) -> Vec<u8> {
    let mut frame = (data.len() as u32 + 8).to_le_bytes().to_vec();
    frame.extend([147, 51, 69, 198]);
    frame.extend((data.len() as u32).to_be_bytes());
    frame.extend(data);
    frame
}
pub fn receipts(rows: &[Value], mask: u16) -> Vec<u8> {
    let mut buf = vec![];
    for r in rows {
        assert_eq!(r.as_array().unwrap().len(), 11);
        for (i, width) in [1, 6, 6, 1, 4, 4, 6, 6, 6, 6, 6].into_iter().enumerate() {
            if mask & (1 << i) != 0 {
                let v = num(&r[i]);
                assert!(v < 1 << (width * 8));
                buf.extend(&v.to_le_bytes()[..width]);
            }
        }
    }
    buf
}
#[derive(Default)]
pub struct Samples([BTreeMap<&'static str, Vec<u64>>; 2]);
impl Samples {
    pub fn measure(
        &mut self,
        key: &'static str,
        cmd: &mut Command,
        input: &[u8],
        rss: bool,
    ) -> Vec<u8> {
        let (bytes, n) = observe(cmd, input, rss);
        self.0[usize::from(rss)].entry(key).or_default().push(n);
        bytes
    }
    pub fn result(&self, summary: bool) -> Value {
        let mut v = json!({"repeats":5,"samples_ns":self.0[0],"samples_rss":self.0[1]});
        if summary {
            for (i, name) in ["cold_ns", "peak_rss_bytes"].iter().enumerate() {
                for (&k, xs) in &self.0[i] {
                    v[*name][k] = json!(med::<5>(xs.as_slice().try_into().unwrap()));
                }
            }
        }
        v
    }
}
fn balance_bytes(body: &[u8], questions: &Rows) -> Vec<u8> {
    let answers = lines(body);
    assert_eq!(answers.len(), questions.len());
    let mut out = vec![];
    for (v, q) in answers.iter().zip(questions) {
        assert_eq!(v["who"], format!("a{}", q[1]));
        out.extend(purse(v).into_iter().flat_map(u64::to_le_bytes));
    }
    out
}

pub(super) fn inputs(train: bool) -> (Rows, Rows) {
    if train {
        let rows = workload(4096);
        let questions: Rows = (0..4096).map(|i| [0, i % 64, 0, 0]).collect();
        return (rows, questions);
    }
    let mut rows = vec![[2, 65535, 0, 17], [3, 65535, 0, 33], [7, 65535, 0, 40]];
    rows.extend(workload(1025));
    let questions: Rows = [65535, 65534]
        .into_iter()
        .chain(0..64)
        .map(|a| [0, a, 0, 0])
        .collect();
    (rows, questions)
}
pub(super) fn plans(c: &mut Channel) -> Value {
    json!([true, false].map(|train| {
        let (rows, qs) = inputs(train);
        super::joined::Plan::new(c, &rows, &qs).reads
    }))
}
fn holdout(c: &mut Channel, v: &mut Value, code: &[u8]) {
    let [write, read, save, load] = [0, 1, 2, 3].map(|i| num(&v["route"][i][0]));
    let stage = Stage::new();
    let reference = stage.dir("ref");
    let winner = stage.dir("winner");
    let matched = stage.dir("matched");
    let (rows, questions) = inputs(false);
    let body = text(&rows);
    let ack = add(&reference, &body);
    let reply = run(&mut bridge(&winner, write, true), &block(&rows, code));
    let rev = hex::decode(sha(&body)).unwrap();
    check_bytes(&reply[..32], &rev);
    let query = text(&questions);
    let snap = snapshot(&reference, &query);
    let answer = run(&mut bridge(&winner, read, false), &ids(&questions));
    check_bytes(&answer, &[rev, balance_bytes(&snap, &questions)].concat());
    check_bytes(&run(&mut bridge(&matched, save, true), &body), &ack);
    check_bytes(&run(&mut bridge(&matched, load, false), &query), &snap);
    let isolated = stage.dir("combined");
    let mode = num(&v["commit_view"]["route"][0]);
    let plan = super::joined::Plan::new(c, &rows, &questions);
    let result = run(&mut plan.host(&isolated, mode), &plan.bytes);
    v["commit_view"]["plans"][1] = plan.reads.clone();
    v["commit_view"]["writes"][1] = plan.writes.clone();
    v["commit_view"]["holdout"] = json!([mode, plan.receipt(&result, &ack, &snap)]);
    let dedicated = stage.dir("view");
    let program = stage.dir("program");
    let output = run(&mut plan.view(&dedicated), &plan.bytes);
    v["view_bin"][1] = plan.receipt(&output, &ack, &snap);
    let output = run(&mut plan.program.host(&program), &plan.program.bytes);
    let prior = stage.dir("prior");
    check_bytes(
        &run(&mut plan.program.prior(&prior), &plan.program.bytes),
        &output,
    );
    v["program"][1] = json!([plan.program.witness(), plan.receipt(&output, &ack, &snap)]);
    for path in [
        &winner, &matched, &reference, &isolated, &dedicated, &program, &prior,
    ] {
        check_bytes(&history(path), &body);
    }
    v["holdout"] = json!([rows.len(), questions.len(), sha(&body), sha(&answer)]);
    v["matched"][1] = digest(&[&body, &ack, &query, &snap]);
}
struct Job<'a>(&'static str, Command, &'a [u8]);
type Output = BTreeMap<&'static str, Vec<u8>>;
fn trial(
    stage: &Stage,
    packets: &[Vec<u8>],
    queries: &[Vec<u8>],
    i: usize,
    samples: &mut Samples,
    data: &[u8],
    plan: &super::joined::Plan,
) -> Output {
    let [db, raw, compiled, binary, project, tape, base, index]: [PathBuf; 8] = [
        "wtn", "raw", "kernel", "binary", "project", "tape", "base", "index",
    ]
    .map(|n| stage.dir(n));
    let retained = stage.dir("joined");
    let compact = stage.dir("joined_index");
    let dedicated = stage.dir("view");
    let program = stage.dir("program");
    let prior = stage.dir("prior");
    let folders = [
        &db, &raw, &compiled, &binary, &project, &tape, &base, &index, &retained, &compact,
        &dedicated, &program, &prior,
    ];
    let mut jobs = vec![
        Job("wtn.add", wtn(&db, "add"), data),
        Job("bridge.3", bridge(&raw, 3, true), &packets[0]),
        Job("bridge.3.kernel", bridge(&compiled, 3, true), &packets[1]),
        Job("bridge.4", bridge(&binary, 4, true), &packets[2]),
        Job("bridge.6", bridge(&project, 6, true), &packets[2]),
        Job(
            "zyme.38",
            {
                let mut cmd = zyme();
                cmd.arg("0");
                cmd
            },
            &packets[3],
        ),
        Job("zyme.69", zyme(), &packets[4]),
        Job("bridge.69.3", bridge(&tape, 69, true), &packets[5]),
        Job("bridge.70", bridge(&base, 70, true), data),
        Job("bridge.72", bridge(&index, 72, true), data),
        Job("bridge.74", plan.host(&retained, 74), &plan.bytes),
        Job("bridge.76", plan.host(&compact, 76), &plan.bytes),
        Job("view.76", plan.view(&dedicated), &plan.bytes),
        Job(
            "program.78",
            plan.program.host(&program),
            &plan.program.bytes,
        ),
        Job("prior.78", plan.program.prior(&prior), &plan.program.bytes),
    ];
    let mut reads = [
        Job("wtn.snapshot", wtn(&db, "snapshot"), &queries[0]),
        Job("bridge.71", bridge(&base, 71, false), &queries[0]),
        Job("bridge.73", bridge(&index, 73, false), &queries[0]),
        Job("bridge.0", bridge(&raw, 0, false), &queries[1]),
        Job("bridge.5", bridge(&binary, 5, false), &queries[2]),
        Job("bridge.7", bridge(&project, 7, false), &queries[2]),
        Job("bridge.69.0", bridge(&tape, 69, false), &queries[3]),
    ];
    if i % 2 == 1 {
        reads.reverse();
    }
    let width = jobs.len();
    jobs.rotate_left(i * 5 % width);
    super::joined::program::alternate(&mut jobs, i, |job| match job.0 {
        "prior.78" => 1,
        "program.78" => 78,
        _ => 0,
    });
    reads.rotate_left(i * 3 % 7);
    jobs.extend(reads);
    let mut output = Output::new();
    for rss in [false, true] {
        for Job(name, cmd, input) in &mut jobs {
            let reply = samples.measure(name, cmd, input, rss);
            if rss {
                check_bytes(&reply, &output[name]);
            } else {
                assert!(output.insert(*name, reply).is_none());
            }
        }
        for p in folders {
            check_bytes(&history(p), data);
            if !rss {
                fs::remove_file(p.join("market.deals")).unwrap();
            }
        }
    }
    output
}
pub(super) fn bench(c: &mut Channel) -> Value {
    let (rows, questions) = inputs(true);
    let data = text(&rows);
    let rev = hex::decode(sha(&data)).unwrap();
    let code: Vec<u8> =
        serde_json::from_value(c.call(&json!([19, file("bridge/program.json")]))[1].clone())
            .unwrap();
    let pack = tape(&rows, 2047);
    let wire = [vec![3], empty(), pack.clone()].concat();
    let packets = [
        line(&json!([3, empty(), rows])),
        line(&json!([3, empty(), code, split(&rows)])),
        block(&rows, &code),
        line(&json!([38, rows])),
        packed(&pack),
        wire,
    ];
    let queries = [
        text(&questions),
        line(&json!([0, questions])),
        ids(&questions),
        [vec![0], tape(&questions, 2047)].concat(),
    ];
    let plan = super::joined::Plan::new(c, &rows, &questions);
    let mut samples = Samples::default();
    let mut record = Value::Null;
    for i in 0..5 {
        let output = trial(
            &Stage::new(),
            &packets,
            &queries,
            i,
            &mut samples,
            &data,
            &plan,
        );
        let get = |k: &str| output[k].as_slice();
        let ack = get("wtn.add");
        let answer = get("wtn.snapshot");
        assert_eq!(decode(ack), json!({"added":rows.len()}));
        for k in ["bridge.70", "bridge.72"] {
            check_bytes(get(k), ack);
        }
        for k in ["bridge.71", "bridge.73"] {
            check_bytes(get(k), answer);
        }
        let model = decode(get("zyme.38"));
        assert_eq!(model[0], 38);
        let rs = model[1].as_array().unwrap();
        assert_eq!(rs.len(), rows.len());
        assert!(rs.iter().all(|r| r[0] == 1));
        let native = decode(get("bridge.3"));
        assert_eq!(native, decode(get("bridge.3.kernel")));
        assert!(
            native[0] == 3
                && native[1] == json!(rev)
                && native[5] == rows.len()
                && native[6] == model[1]
        );
        let mut header = rev.clone();
        for k in 2..6 {
            header.extend(num(&native[k]).to_le_bytes());
        }
        for k in ["bridge.4", "bridge.6"] {
            check_bytes(get(k), &header);
        }
        let balances = decode(get("bridge.0"));
        assert!(balances[0] == 0 && balances[1] == json!(rev));
        let results = balances
            .as_array()
            .unwrap()
            .last()
            .unwrap()
            .as_array()
            .unwrap();
        let expected = balance_bytes(answer, &questions);
        assert_eq!(results.len(), questions.len());
        for (r, p) in results.iter().zip(expected.as_chunks::<16>().0) {
            assert_eq!(r[0], 1);
            for k in 0..2 {
                assert_eq!(
                    r[k + 1],
                    u64::from_le_bytes(p[k * 8..k * 8 + 8].try_into().unwrap())
                );
            }
        }
        let view = [rev.clone(), expected].concat();
        for k in ["bridge.5", "bridge.7"] {
            check_bytes(get(k), &view);
        }
        let all = receipts(rs, 2047);
        check_bytes(get("zyme.69"), &packed(&all));
        check_bytes(get("bridge.69.3"), &[header, all.clone()].concat());
        check_bytes(
            get("bridge.69.0"),
            &[rev.clone(), vec![0; 32], receipts(results, 2047)].concat(),
        );
        let train = ["bridge.74", "bridge.76"].map(|k| plan.receipt(get(k), ack, answer));
        assert_eq!(train[0], train[1]);
        let view_bin = plan.receipt(get("view.76"), ack, answer);
        assert_eq!(view_bin, train[0]);
        check_bytes(get("program.78"), get("prior.78"));
        let program = plan.receipt(get("program.78"), ack, answer);
        assert_eq!(program, train[0]);
        let observed = json!({"program":[[plan.program.witness(),program],null],"view_bin":[view_bin,null],"commit_view":{"train":train,"plans":[plan.reads,null],"writes":[plan.writes,null]},"n":rows.len(),"bytes":data.len(),"tape":[69,2047,packets[5].len(),queries[3].len(),all.len(),sha(&all)],"matched":[digest(&[&data,ack,&queries[0],answer]),null],"wtn":"wtn","zyme":"wtn-zyme"});
        if i > 0 {
            assert_eq!(record, observed);
        }
        record = observed;
    }
    for (key, v) in samples.result(true).as_object().unwrap() {
        record[key] = v.clone();
    }
    record["route"] = json!([4, 5, 70, 71].map(|k| choose(c, &record, k)));
    record["commit_view"]["baseline"] = super::judge::combined(&record);
    record["commit_view"]["route"] = choose(c, &record, 74);
    holdout(c, &mut record, &code);
    record["held"] = super::held::bench(c);
    record["append"] = super::append::bench(c);
    record["series"] = series(c);
    record["program_full"] = super::joined::program::full(c);
    record["program_prior"] = super::joined::program::identities();
    record
}

pub(super) fn series(c: &mut Channel) -> Value {
    let rows = workload(65536);
    let rev = sha(&[]);
    let ask = json!([2, 65536, (0..64).map(|i| [i]).collect::<Vec<_>>()]);
    let literal = json!([64, 76, rev, rows, ask]);
    let fit = json!([64, 3, rows]);
    let selected = c.call(&fit);
    let program = json!([64, 76, rev, selected[2], ask]);
    let answer = c.call(&literal);
    assert_eq!(answer[0], 64);
    assert_eq!(selected[0], 64);
    assert_eq!(answer, c.call(&program));
    assert_eq!(answer[3], Value::Null);
    let expected = [line(&answer), line(&selected)];
    let frames = [line(&literal), line(&fit), line(&program)];
    let keys = ["literal", "fit", "reuse"];
    let mut samples = Samples::default();
    for i in 0..5 {
        let mut order = [0, 1, 2];
        order.rotate_left(i % 3);
        for rss in [false, true] {
            if rss {
                order.reverse();
            }
            for j in order {
                let output = samples.measure(keys[j], zyme().arg("0"), &frames[j], rss);
                check_bytes(&output, &expected[usize::from(j == 1)]);
            }
        }
    }
    let mut record = samples.result(true);
    record["witness"] = json!([
        selected[1],
        answer[1][3],
        answer[2],
        frames.each_ref().map(Vec::len),
        expected.each_ref().map(Vec::len)
    ]);
    record
}
