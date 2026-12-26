use super::{Channel, judge::sha};
use serde_json::{Value, json};
use std::{
    env, fs,
    io::Write,
    os::unix::fs::DirBuilderExt,
    path::{Path, PathBuf},
    process::{self, Command, Output, Stdio},
    sync::atomic::{AtomicU64, Ordering},
    time::Instant,
};

pub const ALL: [u64; 10] = [
    511,
    0,
    65535,
    0,
    65535,
    0,
    65535,
    1 << 56,
    4000000000,
    65536,
];
pub fn empty() -> Vec<u8> {
    hex::decode(sha(b"")).unwrap()
}
pub fn decode(b: &[u8]) -> Value {
    serde_json::from_slice(b).unwrap()
}
pub fn line(v: &Value) -> Vec<u8> {
    let mut bytes = serde_json::to_vec(v).unwrap();
    bytes.push(b'\n');
    bytes
}
pub fn lines(b: &[u8]) -> Vec<Value> {
    b.strip_suffix(b"\n")
        .unwrap()
        .split(|&x| x == b'\n')
        .map(decode)
        .collect()
}
pub fn digest(packets: &[&[u8]]) -> Value {
    Value::Array(packets.iter().map(|p| json!([p.len(), sha(p)])).collect())
}
pub struct Stage(PathBuf);
impl Stage {
    pub fn new() -> Self {
        static SERIAL: AtomicU64 = AtomicU64::new(0);
        let tmp = env::temp_dir().canonicalize().unwrap();
        loop {
            let path = tmp.join(format!(
                "zyme-perf-{}-{}",
                process::id(),
                SERIAL.fetch_add(1, Ordering::Relaxed)
            ));
            match fs::DirBuilder::new().mode(0o700).create(&path) {
                Ok(()) => return Self(path),
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(e) => panic!("{e}"),
            }
        }
    }
    pub fn dir(&self, name: &str) -> PathBuf {
        let p = self.0.join(name);
        fs::create_dir(&p).unwrap();
        p
    }
}
impl Drop for Stage {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
pub fn history(root: &Path) -> Vec<u8> {
    fs::read(root.join("market.deals")).unwrap()
}
fn executable(name: &str, default: &str) -> PathBuf {
    PathBuf::from(env::var_os(name).unwrap_or_else(|| default.into()))
        .canonicalize()
        .unwrap()
}
pub fn zyme() -> Command {
    Command::new(executable("ZYME", "target/release/wtn-zyme"))
}
pub fn local(root: &Path, name: &str) -> Command {
    let home = env::var_os("ZYME_ADAPTERS")
        .map(PathBuf::from)
        .unwrap_or_else(|| "bridge/target/release".into());
    let exe = home.join(name).canonicalize().unwrap();
    let mut c = Command::new(exe);
    c.current_dir(root);
    isolated(c, root)
}
fn isolated(mut cmd: Command, root: &Path) -> Command {
    cmd.env("HOME", root)
        .env("LINES_KEYS", root.join("keys"))
        .env("LINES_CACHE", root.join("cache"));
    cmd
}
pub fn maker(root: &Path) -> Command {
    let mut c = Command::new(executable("WTN", "../wtn/target/release/wtn"));
    c.arg(root).args(["mcp", "--as", "m"]);
    isolated(c, root)
}
pub fn wtn(root: &Path, op: &str) -> Command {
    let mut c = Command::new(executable("WTN", "../wtn/target/release/wtn"));
    c.arg(root).args([op, "-"]);
    isolated(c, root)
}
pub fn host(root: &Path, mode: u64) -> Command {
    let mut c = local(root, "wtn-zyme-bridge");
    if mode == 10 && env::var_os("ELAN_HOME").is_none() {
        c.env(
            "ELAN_HOME",
            PathBuf::from(env::var_os("HOME").unwrap()).join(".elan"),
        );
    }
    c.arg(mode.to_string()).arg(root);
    c
}
pub fn bridge(root: &Path, mode: u64, write: bool) -> Command {
    let mut c = host(root, mode);
    if write {
        if matches!(mode, 70 | 72) {
            c.arg(sha(&[]));
        }
        c.args(ALL.map(|v| v.to_string()));
    }
    c
}
pub fn session(root: &Path, scope: [u64; 10]) -> Channel {
    Channel::new(host(root, 3).args(scope.map(|v| v.to_string())))
}
pub fn pipe(cmd: &mut Command, input: &[u8]) -> Output {
    let mut child = cmd
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut tx = child.stdin.take().unwrap();
    let send = move || {
        let result = tx.write_all(input);
        drop(tx);
        result
    };
    let (out, wrote) = if input.len() <= 4096 {
        let sent = send();
        (child.wait_with_output().unwrap(), sent)
    } else {
        std::thread::scope(|scope| {
            let thread = scope.spawn(send);
            (child.wait_with_output().unwrap(), thread.join().unwrap())
        })
    };
    if out.status.success() {
        wrote.unwrap();
    }
    out
}
pub fn run(cmd: &mut Command, input: &[u8]) -> Vec<u8> {
    let out = pipe(cmd, input);
    assert!(
        out.status.success() && out.stderr.is_empty(),
        "{:?} {}",
        cmd.get_program(),
        String::from_utf8_lossy(&out.stderr)
    );
    out.stdout
}
pub fn observe(cmd: &mut Command, input: &[u8], rss: bool) -> (Vec<u8>, u64) {
    if !rss {
        let start = Instant::now();
        let out = run(cmd, input);
        return (out, start.elapsed().as_nanos().try_into().unwrap());
    }
    let stage = Stage::new();
    let meter = stage.0.join("rss");
    let mut timed = meter_command(cmd, &meter);
    let out = pipe(&mut timed, input);
    assert!(out.status.success(), "{:?}", out.status);
    (out.stdout, peak(&meter))
}
pub fn meter_command(cmd: &Command, meter: &Path) -> Command {
    let mut timed = Command::new("/usr/bin/time");
    timed.env("LC_ALL", "C").arg("-o").arg(meter);
    #[cfg(target_os = "macos")]
    timed.arg("-l");
    #[cfg(target_os = "linux")]
    timed.args(["-q", "-f", "rss %M"]);
    if let Some(cwd) = cmd.get_current_dir() {
        timed.current_dir(cwd);
    }
    timed
        .arg(cmd.get_program())
        .args(cmd.get_args())
        .envs(cmd.get_envs().map(|(k, v)| (k, v.unwrap())));
    timed
}
pub fn peak(meter: &Path) -> u64 {
    let stats = fs::read_to_string(meter).unwrap();
    #[cfg(target_os = "macos")]
    let bytes = stats
        .lines()
        .find(|l| l.contains("maximum resident set size"))
        .unwrap()
        .split_whitespace()
        .next()
        .unwrap()
        .parse::<u64>()
        .unwrap();
    #[cfg(target_os = "linux")]
    let bytes = stats
        .trim()
        .strip_prefix("rss ")
        .and_then(|s| s.parse::<u64>().ok())
        .and_then(|n| n.checked_mul(1024))
        .unwrap_or_else(|| panic!("rss {stats:?}"));
    assert!(bytes > 0);
    bytes
}
pub fn add(root: &Path, body: &[u8]) -> Vec<u8> {
    let reply = run(&mut wtn(root, "add"), body);
    assert_eq!(
        decode(&reply),
        json!({"added":body.iter().filter(|&&b|b==b'\n').count()})
    );
    reply
}
pub fn snapshot(root: &Path, body: &[u8]) -> Vec<u8> {
    run(&mut wtn(root, "snapshot"), body)
}
pub fn check_bytes(left: &[u8], right: &[u8]) {
    if left != right {
        let at = left
            .iter()
            .zip(right)
            .position(|(a, b)| a != b)
            .unwrap_or(left.len().min(right.len()));
        panic!(
            "{} {} {at} {} {}",
            left.len(),
            right.len(),
            sha(left),
            sha(right)
        )
    }
}
