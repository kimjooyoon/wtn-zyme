mod history;
#[path = "../ordered/wire.rs"]
mod wire;

use history::{History, controls, work};
use serde_json::{Value, from_slice, json, to_vec};
use std::{env, fmt::Write as _, fs};
use wire::{Wire, sha};

type Host = Wire<{ 1 << 20 }>;
type Row = [u64; 8];
const LIMIT: u64 = u64::MAX / 10000;

fn sig(v: &Value) -> String {
    sha(&to_vec(v).unwrap())
}
fn number(v: &Value) -> u64 {
    v.as_u64().unwrap()
}
fn list(v: &Value) -> &[Value] {
    v.as_array().unwrap()
}

fn expected(row: &Row) -> [u64; 2] {
    let mut safe = true;
    let mut improve = 0;
    let mut met = 0;
    assert!(row.iter().all(|v| (1..=LIMIT).contains(v)));
    for (i, &[x, y]) in row.as_chunks::<2>().0.iter().enumerate() {
        let (a, b) = (u128::from(x), u128::from(y));
        safe &= b <= a;
        if b * 100 < a * (if i < 2 { 97 } else { 100 }) {
            improve |= 1 << i;
        }
        if b * (if i < 2 { 1000 } else { 100 }) <= a {
            met |= 1 << i;
        }
    }
    [if safe { improve } else { 0 }, met]
}

fn run(z: &mut Host, rows: &[Row]) -> Vec<[u64; 2]> {
    let values: Vec<_> = rows.iter().map(expected).collect();
    assert_eq!(z.ask(json!([9, 1, rows])), json!([9, 1, values]));
    values
}

fn grid(z: &mut Host, full: bool) -> Value {
    let size = if full { 8_usize } else { 4 };
    let mut rows = Vec::new();
    for mut code in 0..size.pow(4) {
        let mut row = [0; 8];
        for (i, pair) in row.as_chunks_mut::<2>().0.iter_mut().enumerate() {
            let goal = if i < 2 { 1000 } else { 100 };
            let threshold = if i < 2 { 97 } else { 100 };
            *pair = [
                [100, 101],
                [100, threshold],
                [100, threshold - 1],
                [goal, 1],
                [goal - 1, 1],
                [1, 1],
                [LIMIT, 1],
                [LIMIT, LIMIT],
            ][code % size];
            code /= size;
        }
        rows.push(row);
    }
    let values = run(z, &rows);
    let mut rejected = 0;
    for index in [0, 1, 63, 64, 65, 127] {
        for (slot, error) in [
            (0, 7),
            (1, 7),
            (2, 7),
            (3, 7),
            (4, 7),
            (5, 7),
            (6, 7),
            (7, 7),
            (8, 25),
        ] {
            let mut failed = rows[..129].iter().map(|r| r.to_vec()).collect::<Vec<_>>();
            if slot == 8 {
                failed[index].pop();
            } else {
                failed[index][slot] = if slot % 2 == 0 { u64::MAX } else { 0 };
            }
            failed[index + 1][1] = 0;
            assert_eq!(z.ask(json!([9, 1, failed])), json!([-1, error, index]));
            rejected += 1;
        }
    }
    assert_eq!(z.ask(json!([9, 0, [rows[0]]])), json!([-1, 14, 0]));
    run(z, &rows[..2]);
    json!([rows.len(), rejected, sig(&json!([rows, values]))])
}

fn numbers(v: &Value) -> bool {
    v.is_u64() || v.as_array().is_some_and(|xs| xs.iter().all(numbers))
}

struct Trace {
    body: String,
    names: Vec<String>,
}

impl Trace {
    fn packet(job: &Value, built: &Value, plan: &Value) -> Self {
        let dag = &plan[5];
        let terms = [
            &job[3], &built[1], &built[2], &plan[2], &plan[3], &dag[2], &dag[3],
        ];
        assert!(terms.iter().all(|v| numbers(v)));
        let labels = list(&dag[2])
            .iter()
            .map(|r| {
                let parts = list(r)
                    .iter()
                    .map(Value::to_string)
                    .collect::<Vec<_>>()
                    .join(",");
                format!("({parts})")
            })
            .collect::<Vec<_>>()
            .join(",");
        let mut body = String::from(include_str!("template.in"));
        writeln!(
            body,
            "def fixture : Packet := ⟨{},{},{},{},{},[{labels}],{}⟩",
            job[3], built[1], built[2], plan[2], plan[3], dag[3]
        )
        .unwrap();
        body.push_str(include_str!("packet.in"));
        Self {
            body,
            names: [
                "valid",
                "source",
                "allRows",
                "acceptedInputs",
                "verdictProof",
            ]
            .map(String::from)
            .to_vec(),
        }
    }

    fn sample(
        &mut self,
        id: usize,
        row: &Row,
        support: &str,
        raw: [u64; 2],
        chosen: u64,
        met: u64,
    ) {
        let [a, b, c, d, e, f, g, h] = row;
        writeln!(
            self.body,
            "def row{id} := inputs {a} {b} {c} {d} {e} {f} {g} {h}"
        )
        .unwrap();
        writeln!(self.body, "def check{id} : Support := {support}").unwrap();
        writeln!(
            self.body,
            "theorem domain{id} : Legal row{id} := by simp only [Legal,Input]; decide +kernel"
        )
        .unwrap();
        writeln!(self.body,"theorem masks{id} : invoke fixture row{id} = some [(.num,{}),(.num,{})] := by rw [(acceptedInputs domain{id}).1]; decide +kernel",raw[0],raw[1]).unwrap();
        writeln!(self.body,"theorem final{id} : outcomes check{id} (invoke fixture row{id}) = shown {chosen} {met} := by rw [masks{id}]; decide +kernel").unwrap();
        for name in ["domain", "masks", "final"] {
            self.names.push(format!("{name}{id}"));
        }
    }

    fn write(mut self) {
        let names = self
            .names
            .iter()
            .map(|n| format!("``{n}"))
            .collect::<Vec<_>>()
            .join(",");
        writeln!(self.body, "run_cmd Rewards.audit [{names}]").unwrap();
        fs::write(env::var_os("CHOICE_TRACE").unwrap(), self.body).unwrap();
    }
}

fn spec(inputs: &Value, mode: u64, index: usize) -> (u64, Value, u64) {
    let entry = list(inputs).iter().find(|e| e[0] == mode).unwrap();
    let label = &entry[1][index];
    match mode {
        22 => (number(&inputs[0][2]), label.clone(), 1),
        23 => (number(&label[0]), label[1].clone(), 1),
        24 | 25 => (
            number(&label[0]),
            json!(["poll", "reread"][number(&label[2]) as usize]),
            number(&label[1]),
        ),
        _ => unreachable!(),
    }
}

fn has(mask: u64, i: usize) -> bool {
    mask & (1 << i) != 0
}

fn main() {
    let full = env::args().nth(1).unwrap() == "1";
    let pick = env::args().nth(2).and_then(|s| s.parse::<usize>().ok());
    let mut z = Host::open();
    let job = z.ask(json!([62, 7]));
    let program = sig(&job[1]);
    assert_eq!(job[0], 19);
    let built = z.ask(job.clone());
    assert_eq!(built, json!([19, built[1], 8, [], 0, []]));
    let src = &built[1];
    let plan = z.ask(json!([12, src]));
    assert_eq!(plan[0], 12);
    let plan = &plan[1];
    assert_eq!(z.ask(json!([4, src])), json!([4, plan[5]]));
    assert_eq!(z.ask(json!([0, src])), json!([0, 1, [], 8]));
    let mut trace = full.then(|| Trace::packet(&job[1], &built, plan));
    let packet = json!([
        program,
        list(&job[1][3]).len(),
        list(src).len(),
        list(&plan[2]).len(),
        list(&plan[3]).len(),
        sig(&json!([job, built, plan]))
    ]);
    let grid = grid(&mut z, full);
    let inputs: Value = from_slice(include_bytes!("input.json")).unwrap();
    let clock: Value = from_slice(include_bytes!("clock.json")).unwrap();
    let data: Value = from_slice(include_bytes!("confirmation.json")).unwrap();
    let mut sequence = Vec::new();
    let mut rejected = 0;
    let mut verdicts: [Vec<Value>; 4] = Default::default();
    let mut observations: [Vec<Value>; 4] = Default::default();
    let mut summary = Vec::new();
    let mut sources = Vec::new();
    for group in list(&data) {
        let batch = &group["batch"];
        let producer = &group["source"];
        assert_eq!(batch[1], sig(&batch[2]));
        sources.push(producer.clone());
        for link in list(&batch[4]) {
            let mode = number(&link[0]);
            let record = &link[4];
            let body = json!({"v":mode,"external_evidence":0,"source":link[2],"loaded":link[3],"confirmation":record});
            assert_eq!(link[1], sig(&body));
            for (index, m) in list(&record["metrics"]).iter().enumerate() {
                let (orders, state, count) = spec(&inputs, mode, index);
                let size = &m["size"];
                assert_eq!(size[1], if mode == 25 { 1 } else { count });
                let scope = sig(&json!([
                    link[2],
                    group["host"],
                    clock,
                    record["checks"]["sha256"],
                    record["policy"],
                    mode,
                    index,
                    orders,
                    state,
                    count,
                    m["pair"]
                ]));
                let row = [
                    number(&m["ns"][0]),
                    number(&m["ns"][1]),
                    number(&m["rss"][0]),
                    number(&m["rss"][1]),
                    number(&size[0]),
                    number(&size[1]),
                    number(&size[2]),
                    number(&size[3]),
                ];
                let [raw, goal] = run(&mut z, &[row])[0];
                let mut h = History::new(m, &clock, mode >= 24);
                if mode == 24 {
                    sequence.push((scope.clone(), m));
                }
                if mode == 25 {
                    let (previous, prior) = &sequence[index];
                    assert_eq!(spec(&inputs, 24, index), (orders, state.clone(), count));
                    rejected += work(prior, m);
                    h.detail.push(json!([
                        25,
                        index,
                        "same_work",
                        24,
                        previous,
                        prior["size"][1],
                        size[1]
                    ]));
                }
                let keep = if h.resolved { 15 } else { 13 };
                let chosen = raw & keep & !h.fragile;
                let reached = goal & keep;
                let reported = if mode >= 24 { reached } else { goal };
                assert_eq!(
                    m["met"],
                    json!((0..4).map(|i| has(reported, i)).collect::<Vec<_>>())
                );
                let mut details = vec![json!(["scope", scope, size[4], producer, program])];
                let mut worse = Vec::new();
                for (i, p) in row.as_chunks::<2>().0.iter().enumerate() {
                    if p[0] < p[1] {
                        worse.push(520 + i);
                    }
                    observations[i].push(json!([
                        [[520 + i, mode, scope], p],
                        "paired",
                        producer,
                        batch[1],
                        index
                    ]));
                    details.push(json!([520 + i, p, has(chosen, i), has(reached, i)]));
                }
                if !h.resolved {
                    details.push(json!(["unresolved", 521, "launch_peak"]));
                }
                details.extend(h.detail);
                for (i, rows) in verdicts.iter_mut().enumerate() {
                    let metric = 520 + i;
                    let route = if has(chosen, i) { mode } else { 0 };
                    let mut veto = worse.clone();
                    if (has(h.fragile, i) || (i == 1 && !h.resolved)) && !veto.contains(&metric) {
                        veto.push(metric);
                    }
                    let choice = json!([mode, index, orders, state, route, veto, reached]);
                    rows.push(choice.clone());
                    let mut expected = vec![choice];
                    expected.extend_from_slice(&details);
                    assert_eq!(
                        z.ask(json!([62, 6, metric, mode, index])),
                        json!([62, expected])
                    );
                }
                let id = summary.len();
                if let Some(t) = &mut trace {
                    t.sample(id, &row, &h.support, [raw, goal], chosen, reached);
                }
                summary.push(json!([
                    id,
                    mode,
                    index,
                    row,
                    [raw, goal],
                    h.counts,
                    h.resolved,
                    chosen,
                    reached,
                    scope
                ]));
            }
        }
    }
    for i in 0..4 {
        assert_eq!(z.ask(json!([62, 6, 520 + i])), json!([62, verdicts[i]]));
        let measured = z.ask(json!([62, 4, 520 + i]));
        assert_eq!(measured[0], 62);
        assert_eq!(
            list(&measured[1])
                .iter()
                .filter(|v| v[1] == "paired")
                .cloned()
                .collect::<Vec<_>>(),
            observations[i]
        );
    }
    assert_eq!(z.ask(json!([62, 6])), json!([62, verdicts[0]]));
    assert_eq!(z.ask(json!([62, 6, 519])), json!([-1, 27, 1]));
    assert_eq!(z.ask(json!([62, 6, 520, 25, 2])), json!([-1, 36, 0]));
    if let Some(t) = trace {
        t.write();
    }
    let evidence = pick.map(|i| summary[i].clone());
    let seed = sequence[0].1;
    let report = json!({"program":packet,"grid":grid,"controls":controls(&clock,seed,full),"paired":z.calls,
        "sources":sources,"details":4*summary.len(),"work_rejected":rejected,"digest":sig(&json!(summary)),
        "rows":summary,"evidence":evidence});
    println!("{report}");
}
