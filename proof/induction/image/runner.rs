use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeSet,
    env, fs,
    io::{Read, Write},
    process::{Child, Command, Stdio},
};

type Answer = Result<Vec<u8>, (u64, u64)>;

fn number(v: &Value) -> u64 {
    v.as_u64().unwrap()
}

fn words(xs: &[u64]) -> Vec<u8> {
    xs.iter().flat_map(|x| x.to_le_bytes()).collect()
}

fn append_digest(data: &[u8]) -> Vec<u8> {
    let mut sealed = data.to_vec();
    sealed.extend(Sha256::digest(data));
    sealed
}

fn arg(buf: &mut Vec<u8>, id: u32, width: u8) {
    match width {
        0 => {
            assert!(id < 128);
            buf.push(id as u8);
        }
        1 => {
            buf.extend([0xcc, u8::try_from(id).unwrap()]);
        }
        2 => {
            buf.push(0xcd);
            buf.extend(u16::try_from(id).unwrap().to_be_bytes());
        }
        4 => {
            buf.push(0xce);
            buf.extend(id.to_be_bytes());
        }
        _ => unreachable!(),
    }
}

fn binary(buf: &mut Vec<u8>, data: &[u8], width: u8) {
    match width {
        1 => buf.extend([0xc4, u8::try_from(data.len()).unwrap()]),
        2 => {
            buf.push(0xc5);
            buf.extend(u16::try_from(data.len()).unwrap().to_be_bytes());
        }
        4 => {
            buf.push(0xc6);
            buf.extend(u32::try_from(data.len()).unwrap().to_be_bytes());
        }
        _ => unreachable!(),
    }
    buf.extend(data);
}

fn decode(data: &[u8]) -> Value {
    rmp_serde::from_slice(data).unwrap()
}

fn result(raw: Vec<u8>) -> Answer {
    if raw.starts_with(&[0x92, 53, 0xc6]) {
        assert_eq!(
            u32::from_be_bytes(raw[3..7].try_into().unwrap()) as usize,
            raw.len() - 7
        );
        Ok(raw[7..].to_vec())
    } else {
        let (tag, code, at): (i8, u64, u64) = rmp_serde::from_slice(&raw).unwrap();
        assert_eq!(tag, -1);
        Err((code, at))
    }
}

struct Agent {
    child: Child,
    left: u64,
    frames: usize,
    queries: usize,
    batches: usize,
}

impl Agent {
    fn open() -> Self {
        let child = Command::new(env::var_os("ZYME").unwrap())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        Self {
            child,
            left: 65536,
            frames: 0,
            queries: 0,
            batches: 0,
        }
    }

    fn frame(&mut self, buf: &[u8]) -> Vec<u8> {
        assert!((1..1 << 24).contains(&buf.len()));
        let tx = self.child.stdin.as_mut().unwrap();
        tx.write_all(&(buf.len() as u32).to_le_bytes()).unwrap();
        tx.write_all(buf).unwrap();
        tx.flush().unwrap();
        let rx = self.child.stdout.as_mut().unwrap();
        let mut size = [0u8; 4];
        rx.read_exact(&mut size).unwrap();
        let size = u32::from_le_bytes(size) as usize;
        assert!((1..1 << 24).contains(&size));
        let mut data = vec![0; size];
        rx.read_exact(&mut data).unwrap();
        self.frames += 1;
        data
    }

    fn tool(&mut self, mut q: Value) -> Value {
        q["reserve"] = json!(512);
        q["tokens"] = json!(384);
        if self.queries == 0 {
            q["remaining"] = json!(self.left);
        }
        let raw = self.frame(&rmp_serde::to_vec(&json!([52, q])).unwrap());
        self.queries += 1;
        let mut reply = decode(&raw);
        assert_eq!(reply[0], 52);
        let mut page = reply[1].take();
        let left = number(&page["left"]);
        page["left"] = json!(self.left);
        let cost = serde_json::to_vec(&page.to_string()).unwrap().len() as u64 + 5;
        assert!(cost <= 384 && left >= 512);
        assert_eq!(left + cost, self.left);
        self.left = left;
        page.as_object_mut().unwrap().remove("left");
        page
    }

    fn export(&mut self, id: u32, repr: u8) -> Vec<u8> {
        let mut q = vec![0x92, 53];
        arg(&mut q, id, repr);
        let img = result(self.frame(&q)).unwrap();
        assert!(img.len() >= 38);
        assert_eq!(img, append_digest(&img[..img.len() - 32]));
        img
    }

    fn import(&mut self, img: &[u8], repr: u8) -> Value {
        let mut q = vec![0x92, 53];
        binary(&mut q, img, repr);
        decode(&self.frame(&q))
    }

    fn load(&mut self, img: &[u8], repr: u8) -> u32 {
        let reply = self.import(img, repr);
        assert_eq!(reply[0], 53, "{reply}");
        let id = u32::try_from(number(&reply[1])).unwrap();
        assert_eq!(self.export(id, 4), img);
        id
    }

    fn run(&mut self, id: u32, xs: &[u8], r: u8, w: u8) -> Answer {
        let mut q = vec![0x93, 53];
        arg(&mut q, id, r);
        binary(&mut q, xs, w);
        self.batches += 1;
        result(self.frame(&q))
    }

    fn chunks(&mut self, id: u32, bytes: &[u8]) -> u32 {
        let store = self.tool(json!({"call":"image","ref":id,"take":0}));
        let key = &store["ref"];
        assert!(store.get("data").is_none());
        let n = bytes.len().div_ceil(32);
        assert_eq!(store["n"], n);
        let mut cursor = json!({"get":key,"from":0});
        for (i, part) in bytes.chunks(32).enumerate() {
            cursor["take"] = json!(1);
            let mut page = self.tool(cursor);
            assert_eq!(page["ref"], *key);
            assert_eq!(page["n"], n);
            let hex = part.iter().map(|b| format!("{b:02x}")).collect::<String>();
            assert_eq!(page["data"], json!([hex]));
            cursor = page["next"].take();
            if i + 1 < n {
                assert_eq!(cursor, json!({"get":key,"from":i+1}));
            } else {
                assert_eq!(cursor, Value::Null);
            }
        }
        let restored = self.tool(json!({"call":"restore","args":{"get":key}}));
        assert_eq!(restored["data"][0]["examples"], 0);
        let id = u32::try_from(number(&restored["ref"])).unwrap();
        assert_eq!(self.export(id, 2), bytes);
        id
    }

    fn finish(mut self) -> Value {
        drop(self.child.stdin.take());
        let mut tail = vec![];
        self.child
            .stdout
            .take()
            .unwrap()
            .read_to_end(&mut tail)
            .unwrap();
        assert!(tail.is_empty() && self.child.wait().unwrap().success());
        json!({"frames":self.frames,"queries":self.queries,"batches":self.batches,"debit":65536-self.left})
    }
}

struct Evidence {
    text: String,
    proofs: BTreeSet<String>,
    accepted: usize,
    rejected: usize,
}

impl Evidence {
    fn open() -> Self {
        Self {
            text: "import Witness\nimport LiveRefine\n\nnamespace Portable\nopen Octets Refine\n"
                .into(),
            proofs: BTreeSet::new(),
            accepted: 0,
            rejected: 0,
        }
    }

    fn fact(&mut self, name: String, declaration: String) {
        assert!(self.proofs.insert(name.clone()));
        self.text
            .push_str(&format!("theorem {name} : {declaration}\n"));
    }

    fn record(&mut self, bytes: &[u8], input: &[u8], out: &Answer) -> usize {
        let i = self.accepted;
        self.accepted += 1;
        let body = &bytes[..bytes.len() - 32];
        let reply = match out {
            Ok(data) => format!(".inr {data:?}"),
            Err((code, at)) => format!(".inl ({code},{at})"),
        };
        self.text.push_str(&format!("def body{i} : Bytes := {body:?}\nabbrev g{i} := sample body{i}\ndef args{i} : Bytes := {input:?}\ndef reply{i} : Reply := {reply}\n"));
        self.fact(
            format!("saved{i}"),
            format!("Captured body{i} g{i} := capture (by decide +kernel)"),
        );
        self.fact(format!("run{i}"),format!("batch g{i}.eval (Zyme.arity g{i}.nodes) g{i}.code.length args{i} = reply{i} := by decide +kernel"));
        i
    }

    fn connect(&mut self, i: usize, checks: usize, report: &Value) {
        let expected = if report["ok"] == true {
            format!(".pass {}", number(&report["n"]))
        } else {
            let got = match &report["got"] {
                Value::Null => "none".into(),
                Value::Bool(b) => format!("(some (.bit {b}))"),
                n => format!("(some (.num {}))", number(n)),
            };
            format!(".miss {} {got} none", number(&report["at"]))
        };
        self.fact(
            format!("link{i}"),
            format!("Linked p{i} g{i} := link (by decide +kernel)"),
        );
        self.fact(
            format!("portable{i}"),
            format!("Transport p{i} body{i} h{i} := portable saved{i} link{i} v{i}"),
        );
        self.fact(format!("checked{i}"),format!("batch (job p{i}) p{i}.arity g{i}.code.length args{i} = reply{i} ∧ batch (Zyme.invoke p{i}) p{i}.arity g{i}.code.length args{i} = reply{i} := observed link{i} run{i}"));
        self.fact(
            format!("after{i}"),
            format!("review g{i}.stage x{checks} = {expected} := by decide +kernel"),
        );
    }

    fn invalid(&mut self, data: &[u8]) {
        let j = self.rejected;
        self.rejected += 1;
        self.fact(format!("invalid{j}"),format!("∀ d : Digest, restore d (appendDigest d {data:?}) = none := rejected (by decide +kernel)"));
    }

    fn finish(mut self) -> Value {
        let here = "proof/induction/image";
        let spec: Value =
            serde_json::from_str(&fs::read_to_string(format!("{here}/scope.json")).unwrap())
                .unwrap();
        let live = self.proofs.len();
        for (unit, expected) in spec["kernel"].as_object().unwrap() {
            let source = fs::read_to_string(format!("{here}/{unit}.lean")).unwrap();
            let names = source
                .lines()
                .filter_map(|line| line.strip_prefix("theorem "))
                .map(|line| line.split_ascii_whitespace().next().unwrap())
                .collect::<Vec<_>>();
            assert_eq!(json!(names), *expected);
            for name in names {
                assert!(
                    name.chars()
                        .all(|ch| ch.is_ascii_alphanumeric() || ch == '_')
                );
                assert!(self.proofs.insert(name.into()));
            }
        }
        let names = self
            .proofs
            .iter()
            .map(|n| format!("``Portable.{n}"))
            .collect::<Vec<_>>();
        self.text.push_str(&format!(
            "run_cmd Refine.inspectProofs [{}]\nend Portable\n",
            names.join(",")
        ));
        fs::write(env::var_os("IMAGE_CASES").unwrap(), self.text).unwrap();
        json!({"theorems":names.len(),"live":live,"batch_graphs":self.accepted,"wide_graphs":[258],"rejected":self.rejected})
    }
}

fn learned(
    a: &mut Agent,
    b: &mut Agent,
    e: &mut Evidence,
    seed: Value,
    checks: Value,
    rounds: usize,
) {
    let start = e.accepted;
    let mut q = json!({"call":"learn","args":seed});
    let mut history = seed;
    let probe = checks
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|r| r[0].as_array().unwrap().iter().map(number))
        .collect::<Vec<_>>();
    let input = words(&probe);
    for step in 0..=rounds {
        let original = a.tool(q.take());
        let id = u32::try_from(number(&original["ref"])).unwrap();
        assert_eq!(
            original["data"][0]["examples"],
            history.as_array().unwrap().len()
        );
        let img = a.export(id, 0);
        let local = a.chunks(id, &img);
        let other = b.load(&img, [1, 2, 4][step % 3]);
        let actual = b.run(other, &input, 1, 1);
        assert_eq!(actual, a.run(id, &input, 2, 2));
        assert_eq!(actual, a.run(local, &input, 4, 4));
        let mut old = a.tool(json!({"call":"check","ref":id,"args":checks}))["data"][0].take();
        let here = a.tool(json!({"call":"check","ref":local,"args":checks}));
        let there = b.tool(json!({"call":"check","ref":other,"args":checks}));
        let after = &there["data"][0];
        assert_eq!(after, &here["data"][0]);
        q = old
            .as_object_mut()
            .unwrap()
            .remove("next")
            .unwrap_or(Value::Null);
        assert_eq!(&old, after);
        assert!(after.get("next").is_none());
        let expect = after["ok"] == false && history.as_array().unwrap().len() < 16;
        assert_eq!(q.is_object(), expect);
        let examples = b.tool(json!({"call":"examples","ref":other}));
        assert_eq!(examples["data"], json!([]));
        let denied = b.tool(json!({"call":"improve","ref":other,"args":checks}));
        assert_eq!(denied["fault"], "example");
        let retained = b.tool(json!({"call":"check","ref":other,"args":history}));
        assert_eq!(retained["data"][0]["ok"], true);
        let graph = a.tool(json!({"call":"graph","ref":id}));
        let restored = b.tool(json!({"call":"graph","ref":other}));
        assert_eq!(graph["data"], restored["data"]);
        assert_eq!(
            number(&graph["n"]) as usize,
            graph["data"].as_array().unwrap().len()
        );
        let i = e.record(&img, &input, &actual);
        e.connect(i, start, after);
        if step < rounds {
            assert_eq!(q["call"], "improve");
            let at = number(&after["at"]) as usize;
            history.as_array_mut().unwrap().push(checks[at].clone());
        }
    }
}

fn reject(a: &mut Agent, e: &mut Evidence, data: &[u8]) {
    let error = a.import(&append_digest(data), 2);
    assert_eq!(error[0], -1, "{data:?}");
    e.invalid(data);
}

fn op_value(op: u8, x: u64, y: u64) -> Option<u64> {
    let ge = x >= y;
    let eq = x == y;
    match op {
        32 => x.checked_add(y),
        33 => x.checked_sub(y),
        34 => x.checked_mul(y),
        35 => Some(ge.into()),
        36 => Some(x.min(y)),
        37 => Some(x.max(y)),
        38 => x.checked_div(y),
        39 => x.checked_rem(y),
        40 => Some(eq.into()),
        41 => Some((ge && eq).into()),
        42 => Some((ge || eq).into()),
        43 => Some(x.saturating_sub(y)),
        44 => Some(x.abs_diff(y)),
        45 => Some(if ge { y } else { 0 }),
        46 => Some((ge != eq).into()),
        _ => unreachable!(),
    }
}

fn reference(op: u8, xs: &[u64]) -> Answer {
    let mut out = vec![];
    for (i, pair) in xs.chunks_exact(2).enumerate() {
        let value = op_value(op, pair[0], pair[1]).ok_or((7, i as u64))?;
        out.extend(value.to_le_bytes());
    }
    Ok(out)
}

fn operators(a: &mut Agent, b: &mut Agent, e: &mut Evidence) {
    let names = [
        "add",
        "sub",
        "mul",
        "ge",
        "min",
        "max",
        "div",
        "rem",
        "eq",
        "and",
        "or",
        "shortfall",
        "distance",
        "mask",
        "xor",
    ];
    for (op, name) in (32u8..=46).zip(names) {
        let args = match op {
            41 | 42 | 46 => json!([
                ["arg", 0],
                ["arg", 1],
                ["ge", 0, 1],
                ["eq", 0, 1],
                [name, 2, 3]
            ]),
            45 => json!([["arg", 0], ["arg", 1], ["ge", 0, 1], [name, 2, 1]]),
            _ => json!([["arg", 0], ["arg", 1], [name, 0, 1]]),
        };
        let card = a.tool(json!({"call":"compile","args":args,"take":0}));
        let id = u32::try_from(number(&card["ref"])).unwrap();
        let img = a.export(id, 4);
        assert_eq!(img[img.len() - 35], op);
        let loaded = b.load(&img, 1);
        let xs = [5, 2, 3, 3, 0, 1];
        let input = words(&xs);
        let got = b.run(loaded, &input, 4, 1);
        assert_eq!(got, reference(op, &xs));
        e.record(&img, &input, &got);
        for n in [63usize, 64, 65, 129] {
            let mut pairs = (0..n as u64)
                .flat_map(|i| [i + 2, i + 1])
                .collect::<Vec<_>>();
            if n >= 64 {
                let bad = if n == 64 { 63 } else { 64 };
                let pair = match op {
                    32 | 34 => [u64::MAX, 2],
                    33 => [0, 1],
                    _ => [u64::MAX, 0],
                };
                pairs[bad * 2..bad * 2 + 2].copy_from_slice(&pair);
            }
            assert_eq!(b.run(loaded, &words(&pairs), 2, 2), reference(op, &pairs));
        }
    }
}

fn bounds(b: &mut Agent, e: &mut Evidence) {
    for n in [0u64, 127, 128, u64::MAX] {
        let mut data = vec![53, 1, 0, 1, 0];
        if n < 128 {
            data.push(128 + n as u8);
        } else {
            data.push(1);
            data.extend(n.to_le_bytes());
        }
        let img = append_digest(&data);
        let id = b.load(&img, 1);
        let got = b.run(id, &[], 1, 1);
        assert_eq!(got, Err((25, 0)));
        e.record(&img, &[], &got);
    }
    let identity = append_digest(&[53, 1, 0, 1, 0, 10, 0]);
    let id = b.load(&identity, 4);
    let args = words(&(0..65536).collect::<Vec<_>>());
    assert_eq!(b.run(id, &args, 2, 4).unwrap(), args);
    assert_eq!(b.run(id, &vec![0; 65537 * 8], 1, 4), Err((4, 65537)));
    assert_eq!(b.run(id, &[0; 9], 1, 1), Err((25, 0)));
    let empty = b.run(id, &[], 1, 1);
    assert_eq!(empty, Ok(vec![]));
    e.record(&identity, &[], &empty);
    let sparse = append_digest(&[53, 1, 0, 1, 0, 10, 255]);
    let id = b.load(&sparse, 1);
    let values = words(&(0..512).collect::<Vec<_>>());
    assert_eq!(b.run(id, &values, 2, 2), Ok(words(&[255, 511])));
    let invalid = b.run(id, &[0; 8], 1, 1);
    assert_eq!(invalid, Err((25, 0)));
    e.record(&sparse, &[0; 8], &invalid);
    let add = append_digest(&[53, 1, 0, 3, 0, 10, 0, 129, 32, 0, 1]);
    let id = b.load(&add, 1);
    for row in [0usize, 1, 7, 8, 31, 32, 63, 64, 65, 127, 128] {
        let mut xs = vec![0u64; 129];
        xs[row] = u64::MAX;
        xs[128] = u64::MAX;
        assert_eq!(b.run(id, &words(&xs), 2, 2), Err((7, row as u64)));
    }
    let xs = words(&[0, 127, u64::MAX]);
    let out = b.run(id, &xs, 2, 1);
    assert_eq!(out, Err((7, 2)));
    e.record(&add, &xs, &out);
}

fn wide(b: &mut Agent, e: &mut Evidence) {
    for n in [255u16, 256, 257, 258, 2048] {
        let mut data = vec![53, 1, 9];
        data.extend(n.to_le_bytes());
        data.extend([10, 0, 1]);
        data.extend(u64::MAX.to_le_bytes());
        for i in 2..n {
            data.push(if i == n - 1 { 40 } else { 36 });
            let x = if i == 2 { 0 } else { i - 1 };
            if n <= 256 {
                data.extend([x as u8, 1]);
            } else {
                data.extend(x.to_le_bytes());
                data.extend(1u16.to_le_bytes());
            }
        }
        let img = append_digest(&data);
        let id = b.load(&img, 2);
        let mut xs = vec![1u64; 129];
        xs[64] = u64::MAX;
        let mut expected = vec![0u64; 129];
        expected[64] = 1;
        assert_eq!(b.run(id, &words(&xs), 4, 2), Ok(words(&expected)));
        if n == 2048 {
            assert_eq!(b.run(id, &vec![0; 32769 * 8], 4, 4), Err((4, 32769)));
        }
        let last = &data[data.len() - if n <= 256 { 3 } else { 5 }..];
        e.fact(
            format!("wide{n}"),
            format!(
                "readCell (width {n}) {last:?} = some (.bin .eq {} 1,[]) := by decide +kernel",
                n - 2
            ),
        );
        if n == 258 {
            let body = &data[..];
            e.text
                .push_str(&format!("def crossing : Bytes := {body:?}\n"));
            e.fact(
                "wide_graph".into(),
                "Captured crossing (sample crossing) := capture (by decide +kernel)".into(),
            );
        }
    }
}

fn invalid(b: &mut Agent, e: &mut Evidence) -> usize {
    let data = append_digest(&[53, 1, 0, 3, 0, 10, 0, 129, 32, 0, 1]);
    let mut trailing = data.clone();
    trailing.push(0);
    assert_eq!(b.import(&trailing, 1)[0], -1);
    for i in 0..data.len() {
        assert_eq!(b.import(&data[..i], 1)[0], -1);
    }
    let mut bad = data.clone();
    *bad.last_mut().unwrap() ^= 1;
    assert_eq!(b.import(&bad, 1), json!([-1, 31, 0]));
    for raw in [
        vec![],
        vec![53, 1, 0, 0, 0],
        vec![53, 1, 0, 1, 8, 128],
        vec![53, 2, 0, 1, 0, 128],
        vec![53, 1, 3, 1, 0, 128],
        vec![53, 1, 0, 1, 0, 128, 129],
        vec![53, 1, 0, 1, 0, 10],
        vec![53, 1, 0, 1, 0, 1, 127, 0, 0, 0, 0, 0, 0, 0],
        vec![53, 1, 0, 1, 0, 1, 128, 0],
        vec![53, 1, 0, 1, 0, 16, 0],
        vec![53, 1, 0, 1, 0, 47],
        vec![53, 1, 9, 1, 0, 10, 0],
        vec![53, 1, 0, 3, 0, 10, 0, 10, 0, 32, 0, 1],
        vec![53, 1, 0, 3, 0, 10, 0, 129, 32, 0, 2],
        vec![53, 1, 0, 3, 0, 10, 0, 129, 32, 0, 0],
        vec![53, 1, 0, 3, 0, 10, 0, 129, 41, 0, 1],
        vec![53, 1, 0, 3, 0, 10, 0, 129, 40, 0, 1],
        vec![53, 1, 0, 3, 0, 10, 0, 129, 32, 0],
    ] {
        reject(b, e, &raw);
    }
    data.len()
}
fn main() {
    let mut a = Agent::open();
    let mut b = Agent::open();
    let mut e = Evidence::open();
    let seed = json!([[[0], 0], [[2], 4]]);
    learned(
        &mut a,
        &mut b,
        &mut e,
        seed.clone(),
        json!([[[1], 2], [[3], 9]]),
        2,
    );
    learned(
        &mut a,
        &mut b,
        &mut e,
        json!([[[1, 1], 2], [[1, 2], 3]]),
        json!([[[u64::MAX, 1], 2]]),
        1,
    );
    learned(
        &mut a,
        &mut b,
        &mut e,
        json!([[[0], true], [[1], true]]),
        json!([[[2], false]]),
        1,
    );
    learned(&mut a, &mut b, &mut e, seed, json!([[[2], 5]]), 0);
    learned(
        &mut a,
        &mut b,
        &mut e,
        json!((0..16).map(|i| json!([[i], i * 2])).collect::<Vec<_>>()),
        json!([[[17], 52]]),
        0,
    );
    operators(&mut a, &mut b, &mut e);
    bounds(&mut b, &mut e);
    wide(&mut b, &mut e);
    let cuts = invalid(&mut b, &mut e);
    println!(
        "{}",
        json!({"v":1,"scope":"image","kernel":e.finish(),"cuts":cuts,"source":a.finish(),"target":b.finish()})
    );
}
