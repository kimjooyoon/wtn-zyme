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
    let words = decode(result);
    assert_eq!(snapshot(&open(root)), (pin, seed));
    (obsolete, words)
}
