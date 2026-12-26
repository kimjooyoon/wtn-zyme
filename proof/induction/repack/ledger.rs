#[path = "../ordered/wire.rs"]
mod wire;

use serde_json::{Value, from_slice, json, to_vec};
use std::{
    env,
    fmt::Write as _,
    fs,
    io::{BufRead, BufReader, Write},
    path::PathBuf,
    process::{Child, ChildStdout, Command, Stdio},
};
use wire::{Wire, sha};

type Event = [u64; 4];
type View = [u64; 7];

struct Store {
    process: Child,
    reply: BufReader<ChildStdout>,
    file: PathBuf,
}

impl Store {
    fn open(label: &str) -> Self {
        let tmp = env::temp_dir();
        let dir = tmp.join(label);
        fs::create_dir(&dir).unwrap();
        let mut process = Command::new(env::var_os("REPLAY").unwrap())
            .arg("3")
            .current_dir(&dir)
            .env_clear()
            .env("TMPDIR", &tmp)
            .env("HOME", &dir)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let reply = BufReader::new(process.stdout.take().unwrap());
        Self {
            process,
            reply,
            file: dir.join("market.deals"),
        }
    }

    fn submit(&mut self, packet: &Value) -> Value {
        let input = self.process.stdin.as_mut().unwrap();
        writeln!(input, "{packet}").unwrap();
        input.flush().unwrap();
        let mut line = Vec::new();
        assert!(self.reply.read_until(b'\n', &mut line).unwrap() > 0);
        from_slice(&line).unwrap()
    }

    fn verify(&self, data: &[u8]) {
        assert_eq!(fs::read(&self.file).unwrap(), data);
    }
}

impl Drop for Store {
    fn drop(&mut self) {
        drop(self.process.stdin.take());
        if std::thread::panicking() {
            let _ = self.process.kill();
            let _ = self.process.wait();
        } else {
            assert!(self.reply.fill_buf().unwrap().is_empty());
            assert!(self.process.wait().unwrap().success());
        }
    }
}

struct Batch {
    src: Value,
    args: Value,
    rows: Vec<Event>,
    data: Vec<u8>,
    map: Vec<[usize; 3]>,
}

impl Batch {
    fn new(grant: u64, deposit: u64, n: usize) -> Self {
        let mut nodes = vec![json!([1, 1])];
        let mut inputs = vec![json!(b"alpha")];
        let mut rows = vec![];
        let mut data = vec![];
        let mut map = vec![];
        let mut emit = |id: usize, event: Event, statement: &str| {
            rows.push(event);
            map.push([id, data.len(), statement.len()]);
            data.extend_from_slice(statement.as_bytes());
        };
        for (op, amount) in [(0, grant), (1, deposit)] {
            if amount == 0 {
                continue;
            }
            let id = nodes.len();
            nodes.push(json!([1, 0]));
            inputs.push(json!(amount));
            nodes.push(json!([5, op, [0, id]]));
            let label = if op == 0 { "grant" } else { "deposit" };
            emit(
                id + 1,
                [3 - op, 0, 0, amount],
                &format!("{label} alpha {amount}\n"),
            );
        }
        let b = nodes.len();
        nodes.extend([json!([1, 1]), json!([1, 0]), json!([1, 0])]);
        inputs.extend([json!(b"beta"), json!(21), json!(3)]);
        for _ in 0..n {
            emit(nodes.len(), [7, 0, 1, 21], "pay alpha beta 21\n");
            nodes.push(json!([5, 2, [0, b, b + 1]]));
            emit(nodes.len(), [4, 0, 0, 3], "withdraw alpha 3\n");
            nodes.push(json!([5, 3, [0, b + 2]]));
        }
        Self {
            src: json!([2, nodes]),
            args: Value::Array(inputs),
            rows,
            data,
            map,
        }
    }

    fn compile(&self, z: &mut Wire) -> (Value, Value, Value) {
        let ticket = z.ask(json!([45, self.src]));
        assert_eq!(ticket[0], 45);
        let direct = json!([46, ticket[1], self.src, self.args]);
        let expected = json!([46, self.data, self.map]);
        assert_eq!(z.ask(direct.clone()), expected);
        let choice = z.ask(json!([61, self.src, self.args]));
        assert_eq!(choice[0], 61);
        let selected = &choice[1];
        let before = to_vec(&direct).unwrap().len();
        let after = to_vec(selected).unwrap().len();
        assert_eq!(choice[2], json!([before, after]));
        assert_eq!(choice[3], ticket[1]);
        assert_eq!(choice[4], sha(&to_vec(&expected).unwrap()));
        if selected[0] == 58 {
            assert!(after < before);
            assert_eq!(selected[3], json!([3, ticket[1]]));
            let front = self
                .rows
                .iter()
                .take_while(|e| matches!(e[0], 2 | 3))
                .count();
            assert_eq!(selected[2][1], json!([3, 0, front, 2]));
            assert_eq!(
                selected[2][2],
                json!([2, 1, (self.rows.len() - front) / 2 - 1])
            );
            assert_eq!(selected[2][3], json!([1, 0, 2]));
        } else {
            assert_eq!(*selected, direct);
        }
        assert_eq!(z.ask(selected.clone()), expected);
        (direct, selected.clone(), expected)
    }
}

fn adapt(packet: &Value) -> Value {
    let q = json!([[0, []], [1, [b"alpha"]], [1, [b"beta"]]]);
    if packet[0] == 46 {
        json!([packet[1], packet[2], packet[3], q])
    } else {
        json!([packet[1], [58, packet[2]], packet[3][1], q])
    }
}

fn preview(z: &mut Wire, history: &[Event], rows: &[Event], prior: View) -> (usize, View) {
    let mut events = history.to_vec();
    events.extend(rows);
    let end = events.len();
    events.extend([[0, 0, 0, 0], [0, 1, 0, 0]]);
    let raw = z.ask(json!([38, events]));
    assert_eq!(raw[0], 38);
    let results = raw[1].as_array().unwrap();
    assert_eq!(results.len(), end + 2);
    assert!(results[..history.len()].iter().all(|row| row[0] == 1));
    if let Some(first) = results[history.len()..end]
        .iter()
        .position(|row| row[0] == 0)
    {
        return (first + 1, prior);
    }
    let a = &results[end];
    let b = &results[end + 1];
    (
        0,
        [&a[1], &a[2], &b[1], &b[2], &a[8], &a[9], &a[10]].map(|n| n.as_u64().unwrap()),
    )
}

fn verify_reads(rows: &Value, [fa, ea, fb, eb, ff, ef, w]: View, issued: u64) {
    let people = fa + ea + fb + eb;
    assert_eq!(people + ff + ef + w, issued);
    assert_eq!(
        rows[0],
        json!({"adds_up":true,"issued":issued,"places":{
        "people":people,"held":0,"expired":0,"fees":ff+ef,"withdrawn":w}})
    );
    for (i, who, free, earned) in [(1, "alpha", fa, ea), (2, "beta", fb, eb)] {
        assert_eq!(
            rows[i],
            json!({"who":who,"has":free+earned,
            "can_withdraw":(free>0).then_some(earned),"today":0,"held":[]})
        );
    }
}

fn witness(
    live: &mut String,
    names: &mut Vec<String>,
    id: usize,
    batch: &Batch,
    n: usize,
    reply: &Value,
) {
    let front = batch.map.len() - 2 * n;
    let [node, end, _] = batch.map[front];
    let marks = |rows: &[[usize; 3]]| {
        rows.iter()
            .map(|[i, p, w]| format!("({i},{p},{w})"))
            .collect::<Vec<_>>()
            .join(",")
    };
    let args = format!(
        "(⟨{:?},[{}]⟩ : Reply) {node} [{:?},{:?}] {}",
        &batch.data[..end],
        marks(&batch.map[..front]),
        b"pay alpha beta 21\n",
        b"withdraw alpha 3\n",
        n - 1
    );
    let actual: Vec<[usize; 3]> = serde_json::from_value(reply[2].clone()).unwrap();
    writeln!(
        live,
        "def observed{id} : Reply := ⟨{},[{}]⟩",
        reply[1],
        marks(&actual)
    )
    .unwrap();
    writeln!(
        live,
        "theorem trace{id} : repeatTail {args} = observed{id} := by decide +kernel"
    )
    .unwrap();
    writeln!(live, "theorem flat{id} : expanded {args} = observed{id} := (exactReply {args}).symm.trans trace{id}").unwrap();
    names.push(format!("``trace{id}"));
    names.push(format!("``flat{id}"));
}

fn main() {
    let mut z = Wire::open();
    let mut flat = Store::open("direct");
    let mut compact = Store::open("chosen");
    let mut history = Vec::new();
    let mut data = Vec::new();
    let mut prior = [0u64; 7];
    let mut issued = 0;
    let mut names = vec![];
    let mut live = String::from("import Settlement\nopen Repack\n");
    let mut fixtures = vec![(23, 217, 8, 0), (0, 144, 8, 0)];
    for i in 0..8 {
        fixtures.push((0, 24 * i + 20, 8, 2 * i + 2));
        fixtures.push((0, 24 * i + 22, 8, 2 * i + 3));
    }
    fixtures.push((0, 72, 3, 0));
    let mut accepted = 0;
    let mut refused = vec![];
    let mut rejected = 0;
    let mut seen = None;
    let mut receipts = Vec::new();
    for (id, (grant, deposit, n, statement)) in fixtures.into_iter().enumerate() {
        let batch = Batch::new(grant, deposit, n);
        let (direct, packet, reply) = batch.compile(&mut z);
        assert_eq!(packet[0], if n == 8 { 58 } else { 46 });
        let (index, after) = preview(&mut z, &history, &batch.rows, prior);
        assert_eq!(index, statement as usize);
        let request = adapt(&packet);
        if id == 1 {
            seen = Some((packet[1].clone(), packet[3][1].clone()));
        }
        if index > 0 {
            let (old, source_key) = seen.as_ref().unwrap();
            assert_ne!(&packet[1], old);
            assert_eq!(&packet[3][1], source_key);
            for k in [0, 2] {
                let mut bad = request.clone();
                bad[k] = if k == 0 {
                    old.clone()
                } else {
                    json!("0".repeat(64))
                };
                assert_eq!(compact.submit(&bad), json!([-1, 31, 0]));
                compact.verify(&data);
                rejected += 1;
            }
        }
        let a = flat.submit(&adapt(&direct));
        let b = compact.submit(&request);
        assert_eq!(a, b);
        assert_eq!(a[4], reply);
        if index == 0 {
            assert_eq!(a[0], 0);
            assert_eq!(a[1], json!({"added":batch.rows.len()}));
            history.extend_from_slice(&batch.rows);
            data.extend_from_slice(&batch.data);
            issued += grant + deposit;
            accepted += 1;
        } else {
            assert_eq!(a[0], 1);
            assert_eq!(a[1]["statement"], index);
            assert_eq!(a[1]["error"], "refused");
            assert_eq!(prior, after);
            refused.push(index);
        }
        assert_eq!(a[2], sha(&data));
        flat.verify(&data);
        compact.verify(&data);
        verify_reads(&a[3], after, issued);
        writeln!(live,"theorem row{id} : sample {prior:?} {grant} {deposit} {n} = ({index},{after:?}) := by decide +kernel").unwrap();
        names.push(format!("``row{id}"));
        witness(&mut live, &mut names, id, &batch, n, &a[4]);
        receipts.push(json!([
            id,
            packet[0],
            index,
            a[2],
            sha(&to_vec(&a[1]).unwrap()),
            after,
            [grant, deposit, n],
            direct[1],
            sha(&to_vec(&reply).unwrap()),
            sha(&to_vec(&packet).unwrap())
        ]));
        prior = after;
    }
    live.push_str(&format!("run_cmd Rewards.audit [{}]\n", names.join(",")));
    fs::write(env::var_os("LEDGER_TRACE").unwrap(), live).unwrap();
    let calls = z.calls;
    drop((flat, compact, z));
    println!(
        "{}",
        json!({"cases":receipts.len(),"accepted":accepted,"refused":refused,"rejected":rejected,
        "events":history.len(),"bytes":data.len(),"digest":sha(&data),"issued":issued,
        "last":prior,"calls":calls,"receipts":receipts})
    );
}
