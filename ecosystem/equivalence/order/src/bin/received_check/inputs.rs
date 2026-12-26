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
