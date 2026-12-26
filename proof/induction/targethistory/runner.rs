#[path = "../targetascii/wire.rs"]
mod wire;

use serde_json::{Value, from_value, json};
use std::{
    env,
    fmt::Write as _,
    fs,
    io::Write as _,
    process::{Command, Stdio},
};
use wire::{Pair, sha};

type Plan = (Value, Value);
type Transfer = (Vec<u8>, Vec<u8>);
type Docs = [Vec<u8>; 2];
const FILES: [&str; 2] = ["market.needs", "market.deals"];

fn program(pair: &mut Pair, body: &Value, v: u8) -> Plan {
    let src = json!([v, body]);
    let pin = pair.compile(&src);
    assert_eq!(pin[0], 45);
    assert_eq!(pin[2][0], json!([1, 1, 2]));
    assert_eq!(pin[2][2], json!([5, 6]));
    (src, pin)
}

fn text(data: &[u8]) -> &str {
    std::str::from_utf8(data).unwrap()
}

fn produce(pair: &mut Pair, programs: &[Plan; 2], (claim, recipient): &Transfer) -> Docs {
    let [(v1, k1), (v2, k2)] = programs;
    let args = json!([b"pool", recipient, claim]);
    let previous = pair.old.run(k1, v1, &args);
    let replay = pair.now.run(k1, v1, &args);
    assert_eq!(previous, replay);
    assert_eq!(previous[0], 46);
    let strict = pair.now.run(k2, v2, &args);
    if recipient.is_ascii() {
        assert_eq!(strict, previous)
    } else {
        assert_eq!(strict, json!([-1, 27, 1]))
    }
    let head = b"deposit pool 1000\n".to_vec();
    let tail = format!("pay pool {} 100 {}\n", text(recipient), text(claim)).into_bytes();
    let buf: Vec<u8> = from_value(previous[1].clone()).unwrap();
    assert_eq!(buf, [head.clone(), tail.clone()].concat());
    assert_eq!(
        previous[2],
        json!([[5, 0, head.len()], [6, head.len(), tail.len()]])
    );
    [buf[..head.len()].to_vec(), buf[head.len()..].to_vec()]
}

fn read(index: usize, reader: &[u8], lookup: &[u8], docs: Docs) -> Value {
    let root = env::temp_dir().join(index.to_string());
    fs::create_dir(&root).unwrap();
    for (file, data) in FILES.iter().zip(&docs) {
        fs::write(root.join(file), data).unwrap()
    }
    let mut child = Command::new(env::var_os("READ_HISTORY").unwrap())
        .current_dir(&root)
        .env_clear()
        .env("HOME", &root)
        .env("TMPDIR", &root)
        .env("LINES_CACHE", root.join("cache"))
        .env("LINES_KEYS", root.join("keys"))
        .args([".", "mcp", "--as", text(reader)])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut input = child.stdin.take().unwrap();
    writeln!(
        input,
        "{}",
        json!({"jsonrpc":"2.0","id":0,"method":"initialize","params":{}})
    )
    .unwrap();
    writeln!(
        input,
        "{}",
        json!({"jsonrpc":"2.0","method":"notifications/initialized","params":{}})
    )
    .unwrap();
    let suffix = char::from_u32([160, 769, 44032, 8203][index % 4]).unwrap();
    for (i, (method, name)) in [
        ("tools/call".to_owned(), "reward_status".to_owned()),
        (format!("tools/call{suffix}"), "reward_status".to_owned()),
        ("tools/call".to_owned(), format!("reward_status{suffix}")),
    ]
    .into_iter()
    .enumerate()
    {
        writeln!(input,"{}",json!({"jsonrpc":"2.0","id":i+1,"method":method,
        "params":{"name":name,"arguments":{"id":text(lookup)},"_meta":{"io.github.kimjooyoon/structuredOnly":true}}})).unwrap();
    }
    drop(input);
    let output = child.wait_with_output().unwrap();
    assert!(output.status.success() && output.stderr.is_empty());
    assert_eq!(FILES.map(|name| fs::read(root.join(name)).unwrap()), docs);
    let replies: Vec<Value> = text(&output.stdout)
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    assert_eq!(replies.len(), 4);
    for (i, reply) in replies.iter().enumerate() {
        assert_eq!(reply["id"], i);
    }
    for (i, code) in [-32601, -32602].into_iter().enumerate() {
        assert!(replies[i + 2].get("result").is_none());
        assert_eq!(replies[i + 2]["error"]["code"], code);
    }
    assert!(replies[1].get("error").is_none());
    replies[1]["result"].clone()
}

fn inspect(result: Value, id: &[u8], key: &[u8], spec: &Value) -> [u64; 4] {
    let mut words = [0; 4];
    if result["isError"] == true {
        let raw = result["content"][0]["text"].as_str().unwrap();
        let status = spec["errors"]
            .as_array()
            .unwrap()
            .iter()
            .position(|e| e == &json!(raw.as_bytes()))
            .unwrap();
        assert_eq!(
            result,
            json!({"isError":true,"content":[{"type":"text","text":raw}]})
        );
        words[0] = status as u64;
        return words;
    }
    let returned = &result["structuredContent"];
    let status = spec["status"]
        .as_array()
        .unwrap()
        .iter()
        .position(|s| s == &returned["status"])
        .unwrap();
    let mut expected = json!({"id":text(id),"author":text(id),"receipt":text(key),"scope":"text",
        "status":spec["status"][status],"retracted":false});
    words[0] = status as u64;
    if status == 6 {
        words[1..].copy_from_slice(&["gross", "fee", "net"].map(|k| returned[k].as_u64().unwrap()));
        expected["gross"] = 100.into();
        expected["net"] = 95.into();
        expected["fee"] = 5.into();
        expected["sponsor"] = "pool".into();
    }
    assert_eq!(result, json!({"structuredContent":expected,"content":[]}));
    words
}

fn proof(rows: &[Value]) -> String {
    let mut s = String::from(
        "import Membership\nimport LiveRead\nnamespace TargetHistory\nset_option maxRecDepth 8192\nset_option maxHeartbeats 12000000\ndef samples : List Capture := [\n",
    );
    for (i, row) in rows.iter().enumerate() {
        let q = &row[0];
        let log = row[1]
            .as_array()
            .unwrap()
            .iter()
            .map(|r| format!("⟨{},{}⟩", r[0], r[1]))
            .collect::<Vec<_>>()
            .join(",");
        let end = if i + 1 == rows.len() { "" } else { "," };
        writeln!(
            s,
            "  ⟨⟨{},{},{},{},{}⟩,[{log}],{}⟩{end}",
            q[0], q[1], q[2], q[3], q[4], row[2]
        )
        .unwrap();
    }
    s.push_str(
        "]\ntheorem accepted : samples.all checked = true := by decide +kernel
theorem verified : ∀ s ∈ samples, Verified RewardRead.packet s :=
  all_verified RewardRead.received accepted
run_cmd Rewards.audit [\x60\x60accepted,\x60\x60verified]
end TargetHistory\n",
    );
    s
}

fn main() {
    let spec: Value = serde_json::from_str(include_str!("scope.json")).unwrap();
    let table: Value = serde_json::from_slice(include_bytes!(
        "../../../ecosystem/equivalence/order/received.json"
    ))
    .unwrap();
    let mut pair = Pair::new();
    let programs = [1, 2].map(|v| program(&mut pair, &spec["program"], v));
    assert_ne!(programs[0].1[1], programs[1].1[1]);
    let actors: Vec<Docs> = from_value(spec["seed"].clone()).unwrap();
    let texts: Docs = from_value(spec["texts"].clone()).unwrap();
    let keys = texts
        .each_ref()
        .map(|b| format!("demand-{}", sha(b)).into_bytes());
    assert_ne!(keys[0], keys[1]);
    let statuses: [u64; 8] = from_value(spec["statuses"].clone()).unwrap();
    let mut rows = Vec::new();
    let mut counts = [0; 7];
    let mut covered = 0usize;
    let mut size = 0usize;
    for (i, [author, other]) in actors.into_iter().enumerate() {
        let key = &keys[i % 2];
        let alternate = &keys[(i + 1) % 2];
        let paid = (key.clone(), author.clone());
        let wrong = (key.clone(), other.clone());
        let unrelated = (alternate.clone(), author.clone());
        let [deposit, payment] = produce(&mut pair, &programs, &paid);
        let other_line = produce(&mut pair, &programs, &wrong)[1].clone();
        let unrelated_line = produce(&mut pair, &programs, &unrelated)[1].clone();
        let question = format!(
            "complaint {} by {} \"{}\"\n",
            text(&author),
            text(&author),
            text(&texts[i % 2])
        )
        .into_bytes();
        for (mode, status) in statuses.into_iter().enumerate() {
            let reader = if mode == 3 { &other } else { &author };
            let lookup = if mode == 4 { &other } else { &author };
            let entries = match mode {
                0 => vec![],
                2 => vec![(&wrong, &other_line)],
                5 => vec![(&unrelated, &unrelated_line)],
                6 => vec![(&unrelated, &unrelated_line), (&paid, &payment)],
                7 => vec![(&paid, &payment), (&unrelated, &unrelated_line)],
                _ => vec![(&paid, &payment)],
            };
            let mut ledger = deposit.clone();
            let mut log = Vec::new();
            for (entry, line) in entries {
                log.push(entry);
                ledger.extend(line);
            }
            covered += log.len();
            size += question.len() + ledger.len();
            let digests = [sha(&question), sha(&ledger)];
            let result = read(rows.len(), reader, lookup, [question.clone(), ledger]);
            let words = inspect(result, &author, key, &table);
            assert_eq!(words[0], status);
            counts[status as usize] += 1;
            rows.push(json!([
                [author, lookup, author, reader, key],
                log,
                words,
                digests
            ]));
        }
    }
    let mut report = json!({"rust":{"calls":[pair.old.calls,pair.now.calls],"cases":rows.len(),
        "status":counts,"bytes":size,"transfers":covered,"invalid_controls":2*rows.len(),
        "sha256":sha(&serde_json::to_vec(&rows).unwrap())}});
    if let Some(i) = env::args().nth(1).filter(|s| !s.is_empty()) {
        let k = i.parse::<usize>().unwrap();
        report["selected"] = json!([k, rows[k]]);
    }
    if let Some(path) = env::var_os("HISTORY_TRACE") {
        fs::write(path, proof(&rows)).unwrap();
    }
    println!("{report}")
}
