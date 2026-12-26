use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    env, fs,
    io::{Seek, Write},
    os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt},
    path::{Path, PathBuf},
    process::{Command, Output, Stdio},
    sync::atomic::{AtomicUsize, Ordering},
    time::Instant,
};

#[path = "received/check.rs"]
mod direct;
#[path = "received/meter.rs"]
mod meter;

const HOST: &[u8] = include_bytes!("../../../question.json");
const SPEC: &[u8] = include_bytes!("../../received.json");
const CASES: &[u8] = include_bytes!("../../received.cases.json");
const NAMES: [&str; 2] = ["market.needs", "market.deals"];
type Seed = [Vec<u8>; 2];
type Calls = Vec<(u64, String)>;

struct Root(PathBuf);

impl Root {
    fn new(seed: &Seed) -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let root = env::temp_dir().canonicalize().unwrap().join(format!(
            "zyme-received-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::DirBuilder::new().mode(0o700).create(&root).unwrap();
        let dir = Self(root);
        for (name, data) in NAMES.iter().zip(seed) {
            fs::OpenOptions::new()
                .mode(0o600)
                .create_new(true)
                .write(true)
                .open(dir.0.join(name))
                .unwrap()
                .write_all(data)
                .unwrap();
        }
        dir
    }

    fn read(&self) -> Seed {
        NAMES.map(|name| fs::read(self.0.join(name)).unwrap())
    }

    fn run(&self, exe: &Path, args: &[&str], data: &[u8], rss: bool) -> (Output, u64) {
        let path = self.0.join("input");
        let mut input = fs::OpenOptions::new()
            .mode(0o600)
            .create_new(true)
            .read(true)
            .write(true)
            .open(&path)
            .unwrap();
        fs::remove_file(path).unwrap();
        input.write_all(data).unwrap();
        input.rewind().unwrap();
        let mut cmd = Command::new(exe);
        cmd.current_dir(&self.0)
            .env_clear()
            .env("PATH", env::var_os("PATH").unwrap())
            .env("HOME", &self.0)
            .env("TMPDIR", env::temp_dir())
            .env("LINES_CACHE", self.0.join("cache"))
            .env("LINES_KEYS", self.0.join("keys"))
            .args(args)
            .stdin(Stdio::from(input));
        if rss {
            return meter::capture(&mut cmd);
        }
        let start = Instant::now();
        let out = cmd.output().unwrap();
        (out, start.elapsed().as_nanos() as u64)
    }

    fn query(&self, exe: &Path, args: &[&str], input: &[u8]) -> Vec<u8> {
        let (out, _) = self.run(exe, args, input, false);
        assert!(
            out.status.success() && out.stderr.is_empty(),
            "{:?}",
            out.stderr
        );
        out.stdout
    }

    fn batch(&self, wtn: &Path, input: &str) -> Vec<Value> {
        let bytes = self.query(wtn, &[".", "batch", "-"], input.as_bytes());
        let rows = lines(&bytes);
        assert_eq!(rows.len(), input.lines().count());
        rows
    }

    fn add(&self, wtn: &Path, line: &str) {
        assert!(!line.contains(['\r', '\n']));
        assert_eq!(
            self.batch(wtn, &format!("add {line}\n")),
            [json!({"added":1})]
        );
    }

    fn mcp(&self, wtn: &Path, role: &str, actor: &str, name: &str, args: Value) -> Value {
        let input = rpc([(1, name, args)]);
        let out = self.query(wtn, &[".", "mcp", role, actor], &input);
        let mut rows = lines(body(&out));
        assert_eq!(rows.len(), 1);
        rows.pop().unwrap()
    }
}

impl Drop for Root {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap();
    }
}

fn lines(input: &[u8]) -> Vec<Value> {
    assert_eq!(input.last(), Some(&b'\n'));
    std::str::from_utf8(input)
        .unwrap()
        .lines()
        .map(|s| serde_json::from_str(s).unwrap())
        .collect()
}

fn rpc<'a>(calls: impl IntoIterator<Item = (u64, &'a str, Value)>) -> Vec<u8> {
    let mut data = Vec::new();
    let mut emit = |msg: Value| {
        serde_json::to_writer(&mut data, &msg).unwrap();
        data.push(b'\n');
    };
    emit(
        json!({"jsonrpc":"2.0","id":0,"method":"initialize","params":{
            "protocolVersion":"2025-11-25","capabilities":{},"clientInfo":{"name":"p","version":"1"}
        }}),
    );
    emit(json!({"jsonrpc":"2.0","method":"notifications/initialized","params":{}}));
    for (id, name, args) in calls {
        emit(
            json!({"jsonrpc":"2.0","id":id,"method":"tools/call","params":{
                "name":name,"arguments":args,"_meta":{"io.github.kimjooyoon/structuredOnly":true}
            }}),
        );
    }
    data
}

fn body(data: &[u8]) -> &[u8] {
    let split = data.iter().position(|&b| b == b'\n').unwrap();
    let hello: Value = serde_json::from_slice(&data[..split]).unwrap();
    assert_eq!(hello["id"], 0);
    assert_eq!(hello["result"]["protocolVersion"], "2025-11-25");
    &data[split + 1..]
}

fn hash(data: &[u8]) -> [u8; 32] {
    let hash = deals::hash(data);
    std::array::from_fn(|i| u8::from_str_radix(&hash[i * 2..i * 2 + 2], 16).unwrap())
}

fn wrap(payload: &[u8]) -> Vec<u8> {
    let size = payload.len() as u32;
    [
        (size + 8).to_le_bytes().as_slice(),
        &[0x93, 3, 13, 0xc6],
        &size.to_be_bytes(),
        payload,
    ]
    .concat()
}

fn encode(seed: &Seed, calls: &Calls) -> Vec<u8> {
    let mut data = [hash(SPEC), hash(&seed[0]), hash(&seed[1])].concat();
    data.extend((calls.len() as u16).to_le_bytes());
    for (call, id) in calls {
        data.extend(call.to_le_bytes());
        data.extend((id.len() as u16).to_le_bytes());
        data.extend(id.as_bytes());
    }
    wrap(&data)
}

fn schedule(keys: impl IntoIterator<Item = String>) -> Calls {
    keys.into_iter()
        .enumerate()
        .map(|(i, name)| {
            let id = if i % 2 == 0 {
                (1 << 53) - 1 - i as u64
            } else {
                i as u64
            };
            (id, name)
        })
        .collect()
}

fn checked(row: Value) -> Value {
    assert!(
        row.get("error").is_none() && row["result"].get("isError").is_none(),
        "{}",
        row
    );
    row["result"]["structuredContent"].clone()
}

struct Lab {
    host: Value,
    spec: Value,
    cases: Value,
    wtn: PathBuf,
    program: PathBuf,
    linked: Option<(PathBuf, String)>,
}

fn data(name: &str) -> PathBuf {
    fs::canonicalize(env::var_os(name).unwrap()).unwrap()
}

fn fingerprint(path: &Path) -> String {
    deals::hash(&fs::read(path).unwrap())
}

impl Lab {
    fn open() -> Self {
        let cases: Value = serde_json::from_slice(CASES).unwrap();
        let linked = match (
            env::var_os("WTN_CANDIDATE"),
            env::var("WTN_CANDIDATE_SHA256"),
        ) {
            (None, Err(env::VarError::NotPresent)) => None,
            (Some(p), Ok(check)) => {
                let path = PathBuf::from(p);
                assert!(path.is_absolute() && path.is_file());
                assert_eq!(fingerprint(&path), check);
                Some((path, check))
            }
            _ => panic!(),
        };
        let spec: Value = serde_json::from_slice(SPEC).unwrap();
        assert_eq!(spec["host"][1], deals::hash(HOST));
        Self {
            cases,
            spec,
            host: serde_json::from_slice(HOST).unwrap(),
            linked,
            program: env::current_exe().unwrap().with_file_name("received"),
            wtn: data("WTN"),
        }
    }

    fn actor(&self, index: usize) -> &str {
        self.host["actors"][index].as_str().unwrap()
    }

    fn stamp(&self) -> [String; 3] {
        [
            fingerprint(&self.wtn),
            fingerprint(&self.program),
            self.linked
                .as_ref()
                .map(|(p, _)| fingerprint(p))
                .unwrap_or_default(),
        ]
    }

    fn publish(&self, dir: &Root, actor: usize, id: &str, text: &str) {
        let who = self.actor(actor);
        let value = checked(dir.mcp(
            &self.wtn,
            "--as",
            who,
            "complain",
            json!({"id":id,"text":text}),
        ));
        assert_eq!(value, json!({"author":who,"id":id,"status":"published"}));
    }

    fn setup(&self, amount: u64) -> Seed {
        let dir = Root::new(&[vec![], vec![]]);
        dir.add(&self.wtn, &format!("deposit {} {amount}", self.actor(1)));
        for row in self.host["questions"].as_array().unwrap() {
            assert_eq!(row[3], 1);
            self.publish(
                &dir,
                row[1].as_u64().unwrap() as usize,
                row[0].as_str().unwrap(),
                row[2].as_str().unwrap(),
            );
        }
        let seed = dir.read();
        let old = dir.mcp(
            &self.wtn,
            "--as",
            self.actor(2),
            "reward_status",
            json!({"id":self.host["questions"][0][0]}),
        );
        assert_eq!(old["error"]["code"], -32602);
        assert_eq!(dir.read(), seed);
        seed
    }

    fn pay(&self, source: &Seed, idx: usize, gross: u64) -> (Seed, String) {
        let dir = Root::new(source);
        let who = self.actor(1);
        let row = &self.host["questions"][idx];
        let receiver = self.actor(row[1].as_u64().unwrap() as usize);
        let mut args = json!({"id":row[0],"reward":gross});
        let review = checked(dir.mcp(&self.wtn, "--sponsor", who, "review_reward", args.clone()));
        assert_eq!(&dir.read(), source);
        assert_eq!(review["author"], receiver);
        assert_eq!(review["text"], row[2]);
        assert_eq!(review["sponsor"], who);
        assert_eq!(review["gross"], gross);
        assert_eq!(review["fee"], gross.div_ceil(20));
        assert_eq!(review["net"], gross - gross.div_ceil(20));
        args["review_id"] = review["review_id"].clone();
        let mut stale = args.clone();
        stale["id"] = self.host["questions"][usize::from(idx == 0)][0].clone();
        let wrong = dir.mcp(&self.wtn, "--sponsor", who, "reward_demand", stale);
        assert_eq!(wrong["result"]["isError"], true);
        assert_eq!(&dir.read(), source);
        let paid = checked(dir.mcp(&self.wtn, "--sponsor", who, "reward_demand", args.clone()));
        assert_eq!(paid["status"], "paid");
        for field in [
            "id", "author", "sponsor", "gross", "fee", "net", "receipt", "spend",
        ] {
            assert_eq!(paid[field], review[field]);
        }
        let mut expected = source.clone();
        let key = paid["receipt"].as_str().unwrap().to_owned();
        expected[1].extend(format!("pay {who} {receiver} {gross} {key}\n").as_bytes());
        assert_eq!(dir.read(), expected);
        let repeated = dir.mcp(&self.wtn, "--sponsor", who, "reward_demand", args);
        assert_eq!(repeated["result"]["isError"], true);
        assert_eq!(dir.read(), expected);
        (expected, key)
    }

    fn first(&self, source: &Seed) -> (Seed, Seed) {
        let dir = Root::new(source);
        let row = &self.host["order"];
        let key = &row[0];
        let buyer = self.actor(row[1].as_u64().unwrap() as usize);
        let seller = self.actor(row[2].as_u64().unwrap() as usize);
        checked(dir.mcp(
            &self.wtn,
            "--as",
            buyer,
            "want",
            json!({"id":key,"reward":row[3],"rules":row[4]}),
        ));
        let before = dir.read();
        let rejected = dir.mcp(
            &self.wtn,
            "--as",
            seller,
            "give",
            json!({"id":key,"text":row[5]}),
        );
        assert_eq!(rejected["result"]["isError"], true);
        assert_eq!(before, dir.read());
        checked(dir.mcp(
            &self.wtn,
            "--as",
            seller,
            "give",
            json!({"id":key,"text":row[6]}),
        ));
        let text = checked(dir.mcp(&self.wtn, "--as", buyer, "read", json!({"id":key})));
        assert_eq!(text["value"], row[6]);
        let audit = checked(dir.mcp(&self.wtn, "--as", buyer, "audit", json!({})));
        assert_eq!(audit["adds_up"], true);
        assert_eq!(audit["places"]["fees"], self.host["expected"]["fees"][1]);
        let balances = checked(dir.mcp(
            &self.wtn,
            "--as",
            buyer,
            "balances",
            json!({"people":&self.host["actors"].as_array().unwrap()[1..]}),
        ));
        for (i, expected) in self.host["expected"]["done"]
            .as_array()
            .unwrap()
            .iter()
            .enumerate()
        {
            assert_eq!(&balances["accounts"][self.actor(i + 1)]["earned"], expected);
        }
        let done = dir.read();
        assert!(done[0] == source[0] && done[1].starts_with(&before[1]));
        (before, done)
    }
}

#[derive(Default)]
struct Results {
    proof: Vec<Value>,
    classes: [usize; 7],
    bytes: usize,
    n: usize,
}

fn names(keys: &[Value]) -> Calls {
    schedule(keys.iter().map(|k| k.as_str().unwrap().to_owned()))
}

impl Lab {
    fn compare(
        &self,
        seen: &mut Results,
        tag: usize,
        seed: &Seed,
        actor: usize,
        calls: &Calls,
    ) -> Vec<u8> {
        let actual = Root::new(seed);
        let bin = encode(seed, calls);
        let out = actual.query(&self.program, &["3", &actor.to_string()], &bin);
        assert_eq!(&actual.read(), seed);
        assert_eq!(fs::read_dir(&actual.0).unwrap().count(), 2);
        let rows = lines(&out);
        assert_eq!(rows.len(), calls.len());
        if let Some((peer, _)) = &self.linked {
            let reference = Root::new(seed);
            let raw = rpc(calls
                .iter()
                .map(|(n, key)| (*n, "reward_status", json!({"id":key}))));
            let answer = reference.query(peer, &[".", "mcp", "--as", self.actor(actor)], &raw);
            assert_eq!(&reference.read(), seed);
            assert_eq!(body(&answer), out.as_slice(), "{tag} {actor}");
        }
        let mut receipts = BTreeMap::new();
        for ((id, key), row) in calls.iter().zip(&rows) {
            assert_eq!(row["id"], *id);
            assert_eq!(row["jsonrpc"], "2.0");
            let reply = &row["result"];
            let class = if reply["isError"] == true {
                assert!(reply.get("structuredContent").is_none());
                let msg = reply["content"][0]["text"].as_str().unwrap();
                self.spec["errors"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .position(|v| v == &json!(msg.as_bytes()))
                    .unwrap()
            } else {
                let data = &reply["structuredContent"];
                assert_eq!(data["author"], self.actor(actor));
                assert_eq!(data["id"], key.as_str());
                assert_eq!(data["scope"], "text");
                let code = self.spec["status"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .position(|v| v == &data["status"])
                    .unwrap();
                assert!(code >= 2);
                if code == 6 {
                    let gross = data["gross"].as_u64().unwrap();
                    let fee = gross.div_ceil(20);
                    assert_eq!(data["sponsor"], self.actor(1));
                    assert_eq!(data["fee"], fee);
                    assert_eq!(data["net"], gross - fee);
                    let name = (
                        data["sponsor"].as_str().unwrap(),
                        data["receipt"].as_str().unwrap(),
                    );
                    if let Some(previous) = receipts.insert(name, gross - fee) {
                        assert_eq!(previous, gross - fee);
                    }
                } else {
                    for k in ["sponsor", "fee", "gross", "net"] {
                        assert!(data.get(k).is_none());
                    }
                }
                code
            };
            seen.classes[class] += 1;
        }
        assert!(receipts.len() <= 1);
        seen.n += rows.len();
        seen.bytes += out.len();
        seen.proof.push(json!([
            tag,
            actor,
            calls.len(),
            deals::hash(&bin),
            deals::hash(&out),
            receipts.len(),
            receipts.values().sum::<u64>()
        ]));
        out
    }
}

impl Lab {
    fn rejects(&self, seed: &Seed) -> usize {
        let d = Root::new(seed);
        let queries = schedule(["ocr1".to_owned(), "ocr2".to_owned()]);
        let good = encode(seed, &queries);
        let mut checked = 0;
        let mut reject = |args: &[&str], input: &[u8], code: u8, at: usize| {
            let (p, _) = d.run(&self.program, args, input, false);
            assert_eq!(p.status.code(), Some(1));
            assert!(p.stdout.is_empty());
            assert_eq!(
                p.stderr,
                format!("[-1,{code},{at}]\n").as_bytes(),
                "{checked}"
            );
            assert_eq!(&d.read(), seed);
            checked += 1;
        };
        let ok = ["3", "2"];
        for args in [
            vec![],
            vec!["3"],
            vec!["0", "2"],
            vec!["3", "0"],
            vec!["3", "5"],
            vec!["3", "2", "4"],
        ] {
            reject(&args, &good, 18, 0);
        }
        for i in [0, 4, 5, 6, 7, 8, 11] {
            let mut bad = good.clone();
            bad[i] ^= 1;
            reject(&ok, &bad, 27, 0);
        }
        for (index, at) in [(12, 2), (44, 0), (76, 1)] {
            let mut bad = good.clone();
            bad[index] ^= 1;
            reject(&ok, &bad, 31, at);
        }
        for end in [
            0,
            1,
            11,
            12,
            44,
            76,
            108,
            109,
            110,
            111,
            119,
            good.len() - 1,
        ] {
            let cut = if end < 12 {
                good[..end].to_vec()
            } else {
                wrap(&good[12..end])
            };
            reject(&ok, &cut, 27, 0);
        }
        reject(&ok, &[good.clone(), good.clone()].concat(), 27, 0);
        reject(&ok, &vec![0; 65537], 4, 0);
        reject(&ok, &wrap(&[&good[12..], &[0]].concat()), 27, 2);
        for n in [0, 129] {
            let repeated = vec![(1, "ocr1".into()); n];
            reject(&ok, &encode(seed, &repeated), 4, 0);
        }
        for key in [
            "".into(),
            "x".repeat(501),
            "a b".into(),
            "x#".into(),
            "x\nclaim".into(),
        ] {
            let mut bad = queries.clone();
            bad[1].1 = key;
            reject(&ok, &encode(seed, &bad), 26, 1);
        }
        for id in [0, 1 << 53, u64::MAX, queries[0].0] {
            let mut bad = queries.clone();
            bad[1].0 = id;
            reject(&ok, &encode(seed, &bad), 26, 1);
        }
        let mut invalid = good.clone();
        *invalid.last_mut().unwrap() = 255;
        reject(&ok, &invalid, 26, 1);
        let path = d.0.join(NAMES[0]);
        let extra = d.0.join("other");
        fs::hard_link(&path, &extra).unwrap();
        reject(&ok, &good, 18, 0);
        fs::remove_file(extra).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o640)).unwrap();
        reject(&ok, &good, 18, 0);
        checked
    }

    fn measure(&self, seed: &Seed, calls: &Calls, answer: &[u8]) -> Value {
        let Some((peer, _)) = &self.linked else {
            return Value::Null;
        };
        let requests = rpc(calls
            .iter()
            .map(|(id, name)| (*id, "reward_status", json!({"id":name}))));
        let binary = encode(seed, calls);
        self.measure_pair(peer, seed, calls.len(), &requests, &binary, answer)
    }

    fn measure_pair(
        &self,
        peer: &Path,
        seed: &Seed,
        count: usize,
        requests: &[u8],
        binary: &[u8],
        answer: &[u8],
    ) -> Value {
        let mut metrics = json!({
            "bytes":[requests.len(),binary.len(),answer.len()],
            "operations":score(count as u64,1,100),
            "batches":score(1,1,100)
        });
        for (key, peak) in [("runs", false), ("rss", true)] {
            let n = self.cases["clock"][key].as_u64().unwrap() as usize;
            let mut samples = [vec![], vec![]];
            for i in 0..n {
                for side in [i % 2, 1 - i % 2] {
                    let d = Root::new(seed);
                    let (out, metric) = if side == 0 {
                        d.run(peer, &[".", "mcp", "--as", self.actor(2)], requests, peak)
                    } else {
                        d.run(&self.program, &["3", "2"], binary, peak)
                    };
                    assert!(out.status.success() && out.stderr.is_empty());
                    let actual = if side == 0 {
                        body(&out.stdout)
                    } else {
                        out.stdout.as_slice()
                    };
                    assert_eq!(actual, answer);
                    assert_eq!(&d.read(), seed);
                    samples[side].push(metric);
                }
            }
            let [initial, projected] = samples.each_ref().map(|xs| {
                let mut ordered = xs.clone();
                ordered.sort_unstable();
                assert_eq!(n % 2, 1);
                ordered[n / 2]
            });
            let kind = if peak { "rss" } else { "ns" };
            metrics[kind] = score(initial, projected, 1000);
            metrics[format!("{kind}_samples")] = json!(samples);
        }
        metrics
    }
}

fn score(a: u64, b: u64, limit: u64) -> Value {
    assert!(a > 0 && b > 0);
    json!([a, b, limit, a / b >= limit])
}

fn run(lab: &Lab) -> Value {
    let before = lab.stamp();
    let mut seen = Results::default();
    let list = names(lab.cases["ids"].as_array().unwrap());
    let seed = lab.setup(lab.host["deposit"][1].as_u64().unwrap());
    let gross = lab.host["review"][0].as_u64().unwrap();
    let (paid, key) = lab.pay(&seed, 0, gross);
    assert_eq!(paid, lab.pay(&seed, 1, gross).0);
    let (offered, first) = lab.first(&paid);
    let change = |docs: &Seed, line: &str| {
        let d = Root::new(docs);
        d.add(&lab.wtn, line);
        d.read()
    };
    let retract = "retract ocr2 by mina";
    let unpaid = change(&seed, retract);
    let after = change(&paid, retract);
    let held = change(&seed, &format!("offer {key} pool 20"));
    let other = lab.pay(&seed, 2, gross).0;
    let extra = Root::new(&paid);
    for item in lab.cases["extra"].as_array().unwrap() {
        lab.publish(
            &extra,
            2,
            item[0].as_str().unwrap(),
            item[1].as_str().unwrap(),
        );
    }
    for item in lab.cases["other"].as_array().unwrap() {
        extra.add(&lab.wtn, item.as_str().unwrap());
    }
    let more = extra.read();
    let mut history = Vec::new();
    for (tag, docs) in [&seed, &paid, &first, &unpaid, &after, &held, &other, &more]
        .into_iter()
        .enumerate()
    {
        let mut answers = Vec::new();
        for a in lab.cases["actor"].as_array().unwrap() {
            answers.push(lab.compare(&mut seen, tag, docs, a.as_u64().unwrap() as usize, &list));
        }
        history.push(answers);
    }
    assert_eq!(history[1], history[2]);
    assert_ne!(history[0], history[3]);
    assert_ne!(history[1], history[4]);
    assert_ne!(history[1], history[6]);
    let bank = lab.setup(1_000_000_000);
    let trio = schedule(
        lab.host["questions"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v[0].as_str().unwrap().to_owned()),
    );
    for amount in lab.cases["amount"].as_array().unwrap() {
        let pair = lab.pay(&bank, 0, amount.as_u64().unwrap()).0;
        for actor in [2, 4] {
            lab.compare(&mut seen, 8, &pair, actor, &trio);
        }
    }
    let max = schedule((0..128).map(|i| format!("{}{i:03}", "x".repeat(497))));
    lab.compare(&mut seen, 9, &paid, 2, &max);
    let mut metrics = Vec::new();
    for size in lab.cases["bench"].as_array().unwrap() {
        let count = size.as_u64().unwrap() as usize;
        let d = Root::new(&paid);
        let mut ids = trio.iter().map(|(_, id)| id.clone()).collect::<Vec<_>>();
        let mut append = String::new();
        for i in ids.len()..count {
            let id = format!("ocr{}", i + 1);
            let text = &lab.host["questions"][i % 2][2];
            append.push_str(&format!("add complaint {id} by mina {text}\n"));
            ids.push(id)
        }
        if !append.is_empty() {
            assert!(
                d.batch(&lab.wtn, &append)
                    .iter()
                    .all(|row| row == &json!({"added":1}))
            );
        }
        let calls = schedule(ids);
        let docs = d.read();
        let reply = lab.compare(&mut seen, 10, &docs, 2, &calls);
        assert_eq!(seen.proof.last().unwrap()[5], 1);
        assert_eq!(
            seen.proof.last().unwrap()[6],
            lab.host["expected"]["paid"][1]
        );
        metrics.push(lab.measure(&docs, &calls, &reply));
    }
    let faults = lab.rejects(&paid);
    assert!(seen.classes.iter().all(|&n| n > 0));
    let anchor = deals::hash(&serde_json::to_vec(&seen.proof).unwrap());
    let records = json!({"sha256":anchor,"rows":seen.n,"groups":seen.proof.len(),"bytes":seen.bytes,"classes":seen.classes,"faults":faults});
    assert_eq!(records, lab.cases["expected"]);
    let inspection = direct::check(lab, &paid, &offered, &first, &key);
    assert_eq!(before, lab.stamp());
    json!({
        "checks":records,"inspection":inspection,"clock":lab.cases["clock"],"measure":metrics,
        "candidate":lab.linked.as_ref().map(|(_,d)|d),"wtn":lab.cases["reference"],
        "loaded":[before[0],before[1]],"paired":lab.linked.is_some(),
        "scope":lab.cases["scope"],"credit":lab.cases["credit"],
        "external_income":null,"net_income":null,"sha256":deals::hash(SPEC)
    })
}

fn main() {
    let lab = Lab::open();
    let mut selector = env::args_os().skip(1);
    let mode = selector.next();
    let scope = selector.next();
    assert!(selector.next().is_none());
    let report = match mode {
        Some(tag) if tag == "25" && scope.as_deref() == Some(std::ffi::OsStr::new("1")) => {
            direct::reorder::route::current(&lab, 25)
        }
        _ if scope.is_some() => panic!(),
        Some(tag) if tag == "26" => direct::reorder::route::current(&lab, 26),
        None => run(&lab),
        Some(tag) if tag == "18" => direct::reorder::route::verify(&lab, 18),
        Some(tag) if tag == "19" => direct::reorder::route::verify(&lab, 19),
        Some(tag) if tag == "20" => direct::reorder::route::verify(&lab, 20),
        Some(tag) if tag == "21" => direct::reorder::route::verify(&lab, 21),
        Some(tag) if tag == "22" => direct::reorder::route::verify(&lab, 22),
        Some(tag) if tag == "23" => direct::reorder::route::verify(&lab, 23),
        Some(tag) if tag == "24" => direct::reorder::route::verify(&lab, 24),
        Some(tag) if tag == "25" => direct::reorder::route::verify(&lab, 25),
        _ => panic!(),
    }
    .to_string();
    assert!(report.len() < 4096);
    println!("{report}");
}
