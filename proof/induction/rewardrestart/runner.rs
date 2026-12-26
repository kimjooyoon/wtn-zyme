use serde_json::{Value, from_value, json};
use sha2::{Digest, Sha256};
use std::{
    env,
    fmt::Write as _,
    fs::{self, File},
    io::{self, Read, Write},
    os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt},
    path::{Path, PathBuf},
    process::{Command, Output, Stdio},
};

const NAMES: [&str; 2] = ["market.needs", "market.deals"];
const SPEC: &[u8] = include_bytes!("../../../ecosystem/equivalence/order/received.json");
type Seed = [Vec<u8>; 2];
type Handles = [File; 2];
type Ticket = [u8; 96];
type Words = [u64; 4];

fn digest(x: &[u8]) -> [u8; 32] {
    Sha256::digest(x).into()
}

fn docs(k: usize) -> Seed {
    let head = "complaint ocr1 by mina \"Read Tax\"\n";
    let question = match k {
        3 | 7 => format!("{head}retract ocr1 by mina\n"),
        4 => head.replace("mina", "lee"),
        5 => String::new(),
        _ => head.to_string(),
    };
    let key = format!("demand-{}", hex::encode(digest(b"read tax")));
    let mut ledger = String::from("deposit pool 1000\n");
    match k {
        1 | 4 | 5 | 7 => writeln!(ledger, "pay pool mina 100 {key}").unwrap(),
        2 => writeln!(ledger, "pay pool lee 100 {key}").unwrap(),
        6 => writeln!(ledger, "offer {key} pool 20").unwrap(),
        _ => (),
    }
    [question.into_bytes(), ledger.into_bytes()]
}

fn open(root: &Path) -> Handles {
    NAMES.map(|name| File::open(root.join(name)).unwrap())
}
fn snapshot(files: &Handles) -> (Ticket, Seed) {
    use std::os::unix::fs::FileExt;
    let mut pin = [0; 96];
    let bytes = std::array::from_fn(|i| {
        let meta = files[i].metadata().unwrap();
        assert!(meta.is_file() && meta.len() <= 4096);
        let mut body = vec![0; meta.len() as usize];
        files[i].read_exact_at(&mut body, 0).unwrap();
        let k = i * 16;
        pin[k..k + 8].copy_from_slice(&meta.dev().to_le_bytes());
        pin[k + 8..k + 16].copy_from_slice(&meta.ino().to_le_bytes());
        pin[32 + 2 * k..64 + 2 * k].copy_from_slice(&digest(&body));
        body
    });
    (pin, bytes)
}
fn mask(a: &Ticket, b: &Ticket) -> u8 {
    [(0, 16), (16, 32), (32, 64), (64, 96)]
        .into_iter()
        .enumerate()
        .fold(0, |bits, (i, (lo, hi))| {
            bits | (u8::from(a[lo..hi] != b[lo..hi]) << i)
        })
}
fn pos(m: u8) -> u8 {
    match m & 3 {
        0 => 0,
        2 => 2,
        _ => 1,
    }
}
fn decision(a: u8, b: u8, c: u8) -> u8 {
    for (offset, index) in [
        (0, pos(a)),
        (2, pos(b)),
        (4, pos(c)),
        (6, pos((a ^ b) >> 2)),
        (8, pos((b ^ c) >> 2)),
    ] {
        if index != 0 {
            return offset + index;
        }
    }
    0
}

fn signal(input: &mut impl Read, output: &mut impl Write, index: u8) {
    output.write_all(&[index]).unwrap();
    output.flush().unwrap();
    let mut reply = [0];
    input.read_exact(&mut reply).unwrap();
    assert_eq!(reply, [index]);
}

fn worker() {
    let dir = env::current_dir().unwrap();
    let tmp = env::temp_dir().canonicalize().unwrap();
    assert_eq!(dir.parent(), Some(tmp.as_path()));
    assert!(
        dir.file_name()
            .unwrap()
            .as_encoded_bytes()
            .starts_with(b"zyme-received-")
    );
    assert_eq!(dir.metadata().unwrap().mode() & 0o077, 0);
    let mut input = io::stdin().lock();
    let mut out = io::stdout().lock();
    let mut pin = [0; 96];
    input.read_exact(&mut pin).unwrap();
    let root = Path::new(".");
    let a = snapshot(&open(root)).0;
    signal(&mut input, &mut out, 1);
    let actual = open(root);
    let (b, bytes) = snapshot(&actual);
    signal(&mut input, &mut out, 2);
    let c = snapshot(&open(root)).0;
    let observed = [a, b, c].map(|ticket| mask(&pin, &ticket));
    let mut refusal = 0;
    for (i, ticket) in [a, b, c].iter().enumerate() {
        for j in 0..2 {
            let range = j * 16..(j + 1) * 16;
            if refusal == 0 && ticket[range.clone()] != pin[range] {
                refusal = 1 + (i * 2 + j) as u8
            }
        }
    }
    for (i, pair) in [[a, b], [b, c]].iter().enumerate() {
        for j in 0..2 {
            let range = 32 + j * 32..64 + j * 32;
            if refusal == 0 && pair[0][range.clone()] != pair[1][range] {
                refusal = 7 + (i * 2 + j) as u8
            }
        }
    }
    let response = (
        observed,
        refusal,
        if refusal == 0 { Some(bytes) } else { None },
    );
    out.write_all(&rmp_serde::to_vec(&response).unwrap())
        .unwrap();
}

fn create(path: &Path, bytes: &[u8]) {
    let mut f = fs::OpenOptions::new()
        .create_new(true)
        .write(true)
        .mode(0o600)
        .open(path)
        .unwrap();
    f.write_all(bytes).unwrap();
}
fn folder(tag: &str, seed: &Seed) -> PathBuf {
    let path = env::temp_dir()
        .canonicalize()
        .unwrap()
        .join(format!("zyme-received-{}-{tag}", std::process::id()));
    fs::DirBuilder::new().mode(0o700).create(&path).unwrap();
    for (name, data) in NAMES.iter().zip(seed) {
        create(&path.join(name), data)
    }
    path
}

fn swap(root: &Path, other: &Path, bits: u8) {
    for (i, name) in NAMES.iter().enumerate() {
        if bits >> i & 1 == 0 {
            continue;
        }
        let x = root.join(name);
        let y = other.join(name);
        let temp = other.join("held");
        assert!(!temp.exists());
        fs::rename(&x, &temp).unwrap();
        fs::rename(&y, &x).unwrap();
        fs::rename(&temp, &y).unwrap();
    }
}
fn append(root: &Path, prior: &Seed, after: &Seed) {
    for ((name, old), new) in NAMES.iter().zip(prior).zip(after) {
        let change = new.strip_prefix(old.as_slice()).unwrap();
        if !change.is_empty() {
            fs::OpenOptions::new()
                .append(true)
                .open(root.join(name))
                .unwrap()
                .write_all(change)
                .unwrap();
        }
    }
}

fn process(root: &Path, exe: &str, args: &[&str], data: &[u8]) -> Output {
    let mut child = Command::new(env::var_os(exe).unwrap())
        .current_dir(root)
        .args(args)
        .env_clear()
        .env("HOME", env::temp_dir())
        .env("TMPDIR", env::temp_dir())
        .env("PATH", env::var_os("PATH").unwrap())
        .env("LINES_KEYS", env::temp_dir().join("empty-keys"))
        .env("LINES_CACHE", env::temp_dir().join("empty-cache"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(data).unwrap();
    child.wait_with_output().unwrap()
}
fn zyme(root: &Path, pin: &Ticket) -> Output {
    let size = 96 + 2 + 8 + 2 + 4u32;
    let mut frame = (size + 8).to_le_bytes().to_vec();
    frame.extend([0x93, 3, 13, 0xc6]);
    frame.extend(size.to_be_bytes());
    frame.extend(digest(SPEC));
    frame.extend(&pin[32..]);
    frame.extend(1u16.to_le_bytes());
    frame.extend(1u64.to_le_bytes());
    frame.extend(4u16.to_le_bytes());
    frame.extend(b"ocr1");
    process(root, "READ_ZYME", &["3", "2"], &frame)
}
fn check(out: Output) -> Vec<u8> {
    assert!(
        out.status.success() && out.stderr.is_empty(),
        "{:?}",
        String::from_utf8_lossy(&out.stderr)
    );
    out.stdout
}
fn read(root: &Path, anchor: &Ticket, expected: &Seed) -> (u8, Words) {
    let (pin, seed) = snapshot(&open(root));
    assert_eq!(seed, *expected);
    let raw = concat!(
        "{\"jsonrpc\":\"2.0\",\"id\":0,\"method\":\"initialize\",\"params\":{\"protocolVersion\":\"2025-11-25\",\"capabilities\":{},\"clientInfo\":{\"name\":\"p\",\"version\":\"1\"}}}\n",
        "{\"jsonrpc\":\"2.0\",\"method\":\"notifications/initialized\",\"params\":{}}\n",
        "{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"tools/call\",\"params\":{\"name\":\"reward_status\",\"arguments\":{\"id\":\"ocr1\"},\"_meta\":{\"io.github.kimjooyoon/structuredOnly\":true}}}\n"
    );
    let rpc = check(process(
        root,
        "READ_WTN",
        &[".", "mcp", "--as", "mina"],
        raw.as_bytes(),
    ));
    let cut = rpc.iter().position(|&x| x == b'\n').unwrap();
    let reply = &rpc[cut + 1..];
    let obsolete = pos(mask(anchor, &pin) >> 2);
    let pinned = zyme(root, anchor);
    if obsolete == 0 {
        assert_eq!(check(pinned), reply)
    } else {
        assert_eq!(pinned.status.code(), Some(1));
        assert!(pinned.stdout.is_empty());
        assert_eq!(
            pinned.stderr,
            format!("[-1,31,{}]\n", obsolete - 1).as_bytes()
        );
        assert_eq!(check(zyme(root, &pin)), reply);
    }
    let response: Value = serde_json::from_slice(reply).unwrap();
    assert_eq!(response["id"], 1);
    let result = &response["result"];
    let spec: Value = serde_json::from_slice(SPEC).unwrap();
    let mut words = [0; 4];
    if result["isError"] == true {
        assert!(result.get("structuredContent").is_none());
        let text = result["content"][0]["text"].as_str().unwrap();
        words[0] = spec["errors"]
            .as_array()
            .unwrap()
            .iter()
            .position(|v| v == &json!(text.as_bytes()))
            .unwrap() as u64;
    } else {
        let data = &result["structuredContent"];
        assert_eq!(data["author"], "mina");
        assert_eq!(data["scope"], "text");
        assert_eq!(
            data["receipt"],
            format!("demand-{}", hex::encode(digest(b"read tax")))
        );
        words[0] = spec["status"]
            .as_array()
            .unwrap()
            .iter()
            .position(|s| s == &data["status"])
            .unwrap() as u64;
        if words[0] == 6 {
            assert_eq!(data["sponsor"], "pool");
            words[1..].copy_from_slice(&["gross", "fee", "net"].map(|k| data[k].as_u64().unwrap()));
        } else {
            for k in ["gross", "fee", "net", "sponsor"] {
                assert!(data.get(k).is_none())
            }
        }
    }
    assert_eq!(snapshot(&open(root)), (pin, seed));
    (obsolete, words)
}

fn expected(k: usize) -> Words {
    match k {
        0 => [2, 0, 0, 0],
        1 | 7 => [6, 100, 5, 95],
        2 => [5, 0, 0, 0],
        3 => [3, 0, 0, 0],
        4 => [1, 0, 0, 0],
        5 => [0, 0, 0, 0],
        6 => [4, 0, 0, 0],
        _ => unreachable!(),
    }
}

fn trial(i: usize, [stage, which, first, other]: [u8; 4]) -> Value {
    let before = docs(first.into());
    let alt = docs(other.into());
    let root = folder(&format!("{i}-open"), &before);
    let twin = folder(&format!("{i}-second"), &alt);
    let held = open(&root);
    let pin = snapshot(&held).0;
    let (same, old) = read(&root, &pin, &before);
    assert_eq!(same, 0);
    assert_eq!(old, expected(first.into()));
    if stage == 0 {
        swap(&root, &twin, which)
    }
    if stage == 3 {
        append(&root, &before, &alt)
    }
    let mut reader = Command::new(env::current_exe().unwrap())
        .current_dir(&root)
        .arg("1")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut input = reader.stdin.take().unwrap();
    let mut out = reader.stdout.take().unwrap();
    input.write_all(&pin).unwrap();
    let mut phase = [0];
    out.read_exact(&mut phase).unwrap();
    assert_eq!(phase, [1]);
    if stage == 1 {
        swap(&root, &twin, which)
    }
    if stage == 5 {
        append(&root, &before, &alt)
    }
    input.write_all(&phase).unwrap();
    out.read_exact(&mut phase).unwrap();
    assert_eq!(phase, [2]);
    let during = if matches!(stage, 2 | 4) { first } else { other };
    let picked = docs(during.into());
    let (obsolete, actual) = read(&root, &pin, &picked);
    assert_eq!(actual, expected(during.into()));
    if matches!(stage, 1 | 2) {
        swap(&root, &twin, which)
    }
    if stage == 4 {
        append(&root, &before, &alt)
    }
    input.write_all(&phase).unwrap();
    drop(input);
    let mut buf = Vec::new();
    out.read_to_end(&mut buf).unwrap();
    assert!(reader.wait().unwrap().success());
    let ([a, b, c], refusal, receipt): ([u8; 3], u8, Option<Seed>) =
        rmp_serde::from_slice(&buf).unwrap();
    assert_eq!(refusal, decision(a, b, c));
    assert_eq!(obsolete, pos(b >> 2));
    let changed = (0..2).fold(0u8, |bits, j| bits | (u8::from(before[j] != alt[j]) << j));
    assert_eq!(changed & !which, 0);
    let new = if stage >= 3 {
        changed << 2
    } else {
        which | (changed << 2)
    };
    assert_eq!(
        [a, b, c],
        match stage {
            0 | 3 => [new; 3],
            1 => [0, new, 0],
            2 | 4 => [0, 0, new],
            5 => [0, new, new],
            _ => unreachable!(),
        }
    );
    let endpoint = [a, c].iter().all(|m| m & 3 == 0) && a == c;
    let gated = if let Some(approved) = receipt {
        assert_eq!(refusal, 0);
        assert_eq!(approved, picked);
        let verified = folder(&format!("{i}-verified"), &approved);
        let replay = read(&verified, &snapshot(&open(&verified)).0, &approved);
        assert_eq!(replay, (0, actual));
        Some(replay.1)
    } else {
        assert_ne!(refusal, 0);
        None
    };
    assert_eq!(refusal == 0, (stage == 0 && which == 0) || stage == 3);
    if stage <= 2 {
        assert_eq!(snapshot(&held), (pin, before));
    }
    json!([
        [a, b, c],
        obsolete,
        refusal,
        endpoint,
        first,
        during,
        old,
        actual,
        gated
    ])
}

fn proof(seeds: &[[u64; 3]], rows: &[Value]) {
    let mut source = String::from(
        "import Recorded\nimport LiveRead\nnamespace RewardRestart\nset_option maxRecDepth 4096\nset_option maxHeartbeats 4000000\ndef capture : List Sample := [\n",
    );
    let observation = |j: &Value, r: &Value| {
        let [mask, status, gross] = seeds[j.as_u64().unwrap() as usize];
        assert_eq!(r[0], status);
        let flags = (0..9)
            .map(|i| ((mask >> i & 1) == 1).to_string())
            .collect::<Vec<_>>()
            .join(",");
        format!("⟨⟨{flags}⟩,{gross},{r}⟩")
    };
    for (index, r) in rows.iter().enumerate() {
        let released = if r[8].is_null() {
            "none".to_string()
        } else {
            format!("some {}", r[8])
        };
        let end = if index + 1 == rows.len() { "" } else { "," };
        writeln!(
            source,
            "  ⟨{},{},{},{},{},{},{},{},{released}⟩{end}",
            r[0][0],
            r[0][1],
            r[0][2],
            r[1],
            r[2],
            r[3],
            observation(&r[4], &r[6]),
            observation(&r[5], &r[7])
        )
        .unwrap();
    }
    source.push_str(
        "]\ntheorem accepted : capture.all checked = true := by decide +kernel
theorem witnessed : ∀ t ∈ capture, Verified RewardRead.packet t :=
  exact_rows RewardRead.received accepted
run_cmd Rewards.audit [\x60\x60accepted,\x60\x60witnessed]
end RewardRestart\n",
    );
    fs::write(env::var_os("READ_RESTART").unwrap(), source).unwrap();
}

fn main() {
    let args: Vec<_> = env::args().collect();
    if args.len() == 2 && args[1] == "1" {
        worker();
        return;
    }
    assert_eq!(args.len(), 3);
    let spec: Value = serde_json::from_str(include_str!("scope.json")).unwrap();
    let cases: Vec<[u8; 4]> = from_value(spec["cases"].clone()).unwrap();
    let mut rows = vec![];
    let mut counts = [0; 11];
    let mut copies = 0;
    let mut hidden = 0;
    let mut changed = 0;
    for (i, &case) in cases.iter().enumerate() {
        let r = trial(i, case);
        let denied = r[2].as_u64().unwrap() as usize;
        counts[denied] += 1;
        copies += usize::from(r[1] == 0 && r[0][1].as_u64().unwrap() & 3 != 0);
        hidden += usize::from(r[3] == true && denied != 0);
        changed += usize::from(r[6] != r[7]);
        rows.push(r);
    }
    if args[2] == "1" {
        let seeds: Vec<[u64; 3]> = from_value(spec["seed"].clone()).unwrap();
        proof(&seeds, &rows);
    }
    let mut result = json!({"rust":{"cases":rows.len(),"cuts":counts,"same_content":copies,"hidden":hidden,"different":changed}});
    if !args[1].is_empty() {
        result["selected"] = rows[args[1].parse::<usize>().unwrap()].clone()
    }
    println!("{result}");
}
