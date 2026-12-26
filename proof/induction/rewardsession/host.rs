use crate::fixture::{NAMES, Seed};
use serde_json::{Value, json};
use std::{
    env,
    fs::{self, File, Metadata},
    io::{self, BufRead, BufReader, Read, Write},
    os::{
        fd::AsRawFd,
        unix::{
            fs::{FileExt, MetadataExt},
            process::CommandExt,
        },
    },
    path::{Path, PathBuf},
    process::{Child, ChildStdout, Command, Stdio},
    time::{Duration, Instant},
};

const SLOT: &str = "io.github.kimjooyoon/session";
const LINKS: &str = "io.github.kimjooyoon/links";
const NAMES_KEY: &str = "io.github.kimjooyoon/toolNames";
const STRUCTURED: &str = "io.github.kimjooyoon/structuredOnly";
const ERRORS: [&str; 3] = ["", "market_missing", "market_mismatch"];

pub fn reconnect(code: u8) -> Value {
    json!({"error":ERRORS[code as usize],"outcome":"unknown","retry_payment":false,
        "_links":{"reconnect":{"href":"wtn:market-fds","by":"host","sessions":1,"before":"review",
        "then":{"role":"author","href":"wtn:tools","method":"tools/list",
        "params":{"_meta":{LINKS:true,NAMES_KEY:["reward_status"]}}}}}})
}

fn key(m: &Metadata) -> (u64, u64) {
    assert!(m.is_file());
    (m.dev(), m.ino())
}

pub struct Host {
    root: PathBuf,
    paths: [PathBuf; 4],
    held: [File; 2],
    seed: Seed,
}

impl Host {
    pub fn new(index: usize, seed: Seed) -> Self {
        let root = env::temp_dir().join(format!("receipt-{index}"));
        fs::create_dir(&root).unwrap();
        let peer = root.join("peer");
        fs::create_dir(&peer).unwrap();
        let paths = std::array::from_fn(|i| {
            if i < 2 {
                root.join(NAMES[i])
            } else {
                peer.join(NAMES[i - 2])
            }
        });
        let held = std::array::from_fn(|i| {
            fs::write(&paths[i], &seed[i]).unwrap();
            fs::hard_link(&paths[i], &paths[i + 2]).unwrap();
            File::open(&paths[i]).unwrap()
        });
        let result = Self {
            root,
            paths,
            held,
            seed,
        };
        assert_eq!(result.scan(), [0; 4]);
        result
    }

    pub fn scan(&self) -> [u8; 4] {
        let ids = std::array::from_fn::<_, 2, _>(|i| {
            let fd = &self.held[i];
            let meta = fd.metadata().unwrap();
            assert_eq!(meta.len() as usize, self.seed[i].len());
            let mut data = vec![0; self.seed[i].len()];
            fd.read_exact_at(&mut data, 0).unwrap();
            assert_eq!(data, self.seed[i]);
            key(&meta)
        });
        assert_ne!(ids[0], ids[1]);
        std::array::from_fn(|i| match self.paths[i].metadata() {
            Err(e) if e.kind() == io::ErrorKind::NotFound => 1,
            Ok(m) if key(&m) == ids[i % 2] => 0,
            Ok(_) => {
                assert_eq!(fs::read(&self.paths[i]).unwrap(), self.seed[i % 2]);
                2
            }
            Err(e) => panic!("{e}"),
        })
    }

    pub fn install(&self, signals: [u8; 4]) {
        assert_eq!(self.scan(), [0; 4]);
        for (i, s) in signals.into_iter().enumerate() {
            if s == 0 {
                continue;
            }
            fs::rename(&self.paths[i], self.root.join(i.to_string())).unwrap();
            if s == 2 {
                fs::write(&self.paths[i], &self.seed[i % 2]).unwrap();
            }
        }
        assert_eq!(self.scan(), signals);
    }
    pub fn restore(&self, signals: [u8; 4]) {
        assert_eq!(self.scan(), signals);
        for (i, s) in signals.into_iter().enumerate() {
            if s != 0 {
                fs::rename(self.root.join(i.to_string()), &self.paths[i]).unwrap();
            }
        }
        assert_eq!(self.scan(), [0; 4]);
    }
    fn command(&self, single: bool) -> Command {
        let fds = self.held.each_ref().map(AsRawFd::as_raw_fd);
        assert!(fds.iter().all(|&fd| fd >= 3));
        let mut cmd = Command::new(env::var_os("READ_HOST").unwrap());
        cmd.current_dir(&self.root)
            .env_clear()
            .env("HOME", &self.root)
            .env("TMPDIR", &self.root)
            .env("LINES_CACHE", self.root.join("cache"))
            .env("LINES_KEYS", self.root.join("keys"))
            .args([".", "mcp", "--market-fds"])
            .args(fds.map(|n| n.to_string()))
            .args(["--market-peer", "peer"]);
        if !single {
            cmd.args(["--sessions", "3"]);
        }
        cmd.args(["--as", "mina"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        unsafe {
            cmd.pre_exec(move || {
                for fd in fds {
                    if libc::fcntl(fd, libc::F_SETFD, 0) < 0 {
                        return Err(io::Error::last_os_error());
                    }
                }
                Ok(())
            });
        }
        cmd
    }
    pub fn refused(&self, code: u8) -> u8 {
        let output = self.command(true).output().unwrap();
        assert!(!output.status.success() && output.stdout.is_empty());
        let actual: Value = serde_json::from_slice(&output.stderr).unwrap();
        assert_eq!(actual, reconnect(code));
        reason(&actual)
    }
    pub fn open(&self, modern: bool, then: Option<&Value>) -> Peer {
        let mut child = self.command(then.is_some()).spawn().unwrap();
        let output = BufReader::new(child.stdout.take().unwrap());
        let mut peer = Peer {
            child,
            output,
            modern,
            forms: std::array::from_fn(|_| Value::Null),
        };
        for i in 0..if then.is_some() { 1 } else { 3 } {
            peer.discover(i, then);
        }
        peer
    }
}

#[cfg(target_os = "macos")]
fn opened(pid: u32, path: &Path) -> usize {
    let result = Command::new("/usr/sbin/lsof")
        .env_clear()
        .args(["-nP", "-a", "-p", &pid.to_string(), "-Ff"])
        .arg(path)
        .output()
        .unwrap();
    assert!(result.status.success(), "{:?}", result.stderr);
    result
        .stdout
        .split(|&b| b == b'\n')
        .filter(|s| s.starts_with(b"f"))
        .count()
}

#[cfg(not(target_os = "macos"))]
fn opened(pid: u32, path: &Path) -> usize {
    let wanted = key(&path.metadata().unwrap());
    fs::read_dir(format!("/proc/{pid}/fd"))
        .unwrap()
        .filter_map(|e| fs::metadata(e.ok()?.path()).ok())
        .filter(|m| m.is_file() && (m.dev(), m.ino()) == wanted)
        .count()
}

pub struct Peer {
    child: Child,
    output: BufReader<ChildStdout>,
    modern: bool,
    forms: [Value; 3],
}

impl Drop for Peer {
    fn drop(&mut self) {
        drop(self.child.stdin.take());
        if std::thread::panicking() {
            let _ = self.child.kill();
            let _ = self.child.wait();
            return;
        }
        let status = self.child.wait().unwrap();
        let mut extra = Vec::new();
        self.output.read_to_end(&mut extra).unwrap();
        self.child
            .stderr
            .take()
            .unwrap()
            .read_to_end(&mut extra)
            .unwrap();
        assert!(status.success() && extra.is_empty(), "{extra:?}");
    }
}

impl Peer {
    fn send(&mut self, mut request: Value) {
        if self.modern != (request["params"]["_meta"][SLOT] == 1) {
            let meta = &mut request["params"]["_meta"];
            meta["io.modelcontextprotocol/protocolVersion"] = "2026-07-28".into();
            meta["io.modelcontextprotocol/clientCapabilities"] = json!({});
        }
        writeln!(self.child.stdin.as_mut().unwrap(), "{request}").unwrap();
    }
    fn read(&mut self, id: usize) -> Value {
        let mut line = String::new();
        self.output.read_line(&mut line).unwrap();
        let value: Value = serde_json::from_str(&line).unwrap();
        assert_eq!(value["jsonrpc"], "2.0");
        assert_eq!(value["id"], id);
        value
    }
    fn discover(&mut self, slot: usize, then: Option<&Value>) {
        let modern = self.modern != (slot == 1);
        let (method, group) = if modern {
            ("server/discover", "extensions")
        } else {
            ("initialize", "experimental")
        };
        let mut meta = json!({LINKS:true});
        if then.is_none() {
            meta[SLOT] = slot.into();
        }
        self.send(json!({"jsonrpc":"2.0","id":slot,"method":method,"params":{"_meta":meta}}));
        let cap = self.read(slot);
        let entry = &cap["result"]["capabilities"][group][LINKS];
        assert_eq!(entry["market"]["scope"], "pinned_pair", "{cap}");
        if !modern {
            self.send(json!({"jsonrpc":"2.0","method":"notifications/initialized","params":{"_meta":meta}}));
        }
        let status = &entry["_links"]["status"];
        let lookup = then.unwrap_or(status);
        assert_eq!(lookup["params"], status["params"]);
        assert_eq!(lookup["method"], "tools/list");
        assert_eq!(
            lookup["params"]["_meta"][NAMES_KEY],
            json!(["reward_status"])
        );
        self.send(json!({"jsonrpc":"2.0","id":10+slot,"method":lookup["method"],"params":lookup["params"]}));
        let list = self.read(10 + slot);
        let tools = list["result"]["tools"].as_array().unwrap();
        assert_eq!(tools.len(), 1);
        let form = &tools[0]["_meta"][LINKS]["_links"]["form"];
        assert_eq!(form["method"], "tools/call");
        assert_eq!(form["params"]["name"], "reward_status");
        assert_eq!(form["params"]["_meta"][SLOT], meta[SLOT]);
        self.forms[slot] = form["params"].clone();
    }
    fn request(&mut self, id: usize, slot: usize) {
        let mut params = self.forms[slot].clone();
        params["arguments"] = json!({"id":"ocr1"});
        params["_meta"][STRUCTURED] = true.into();
        self.send(json!({"jsonrpc":"2.0","id":id,"method":"tools/call","params":params}));
    }
    pub fn call(&mut self, id: usize, slot: usize) -> Value {
        self.request(id, slot);
        self.read(id)
    }
    pub fn blocked(
        &mut self,
        id: usize,
        slot: usize,
        host: &Host,
        side: usize,
        signals: [u8; 4],
    ) -> Value {
        let lock = File::open(&host.paths[side]).unwrap();
        lock.lock().unwrap();
        let pid = self.child.id();
        let count = || opened(pid, &host.paths[side]);
        let baseline = count();
        assert!(baseline > 0);
        self.request(id, slot);
        let start = Instant::now();
        while count() <= baseline {
            assert!(start.elapsed() < Duration::from_secs(5));
            std::thread::sleep(Duration::from_millis(1));
        }
        host.install(signals);
        lock.unlock().unwrap();
        self.read(id)
    }
}

pub fn reason(data: &Value) -> u8 {
    ERRORS.iter().position(|s| data["error"] == *s).unwrap() as u8
}

pub fn error(value: &Value, id: usize, code: u8) -> Value {
    let data = &value["error"]["data"];
    assert_eq!(data, &reconnect(code));
    assert_eq!(
        value,
        &json!({"jsonrpc":"2.0","id":id,
        "error":{"code":-32031,"message":ERRORS[code as usize],"data":data}})
    );
    data["_links"]["reconnect"]["then"].clone()
}
