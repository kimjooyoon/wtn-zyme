use serde_json::{Value, from_slice, to_vec};
use sha2::{Digest, Sha256};
use std::{
    env,
    io::{BufRead, BufReader, Read, Write},
    process::{Child, ChildStdout, Command, Stdio},
};

pub fn sha(bytes: &[u8]) -> String {
    hex::encode(Sha256::digest(bytes))
}

struct Peer {
    child: Child,
    out: BufReader<ChildStdout>,
}

impl Peer {
    fn open(args: &[&str]) -> Self {
        let tmp = env::temp_dir();
        let mut child = Command::new(env::var_os("ZYME").unwrap())
            .args(args)
            .current_dir(&tmp)
            .env_clear()
            .env("HOME", &tmp)
            .env("TMPDIR", &tmp)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let out = BufReader::new(child.stdout.take().unwrap());
        Self { child, out }
    }

    fn send(&mut self, bytes: &[u8]) {
        self.child.stdin.as_mut().unwrap().write_all(bytes).unwrap();
    }
}

impl Drop for Peer {
    fn drop(&mut self) {
        drop(self.child.stdin.take());
        if std::thread::panicking() {
            let _ = self.child.kill();
            let _ = self.child.wait();
        } else {
            assert!(self.out.fill_buf().unwrap().is_empty());
            assert!(self.child.wait().unwrap().success());
        }
    }
}

pub struct Wire<const MAX: usize = { 1 << 18 }> {
    packed: Peer,
    lines: Peer,
    pub calls: usize,
}

impl<const MAX: usize> Wire<MAX> {
    pub fn open() -> Self {
        assert!((1..=1 << 24).contains(&MAX));
        Self {
            packed: Peer::open(&[]),
            lines: Peer::open(&["0"]),
            calls: 0,
        }
    }

    pub fn ask(&mut self, query: Value) -> Value {
        let msg = rmp_serde::to_vec(&query).unwrap();
        let mut line = to_vec(&query).unwrap();
        line.push(b'\n');
        self.packed
            .send(&u32::try_from(msg.len()).unwrap().to_le_bytes());
        self.packed.send(&msg);
        self.lines.send(&line);
        let mut header = [0; 4];
        self.packed.out.read_exact(&mut header).unwrap();
        let size = u32::from_le_bytes(header) as usize;
        assert!((1..=MAX).contains(&size));
        let mut body = vec![0; size];
        self.packed.out.read_exact(&mut body).unwrap();
        let mut text = Vec::new();
        assert!(
            self.lines
                .out
                .by_ref()
                .take(MAX as u64)
                .read_until(b'\n', &mut text)
                .unwrap()
                > 0
        );
        assert_eq!(text.pop(), Some(b'\n'));
        let reply: Value = from_slice(&text).unwrap();
        assert_eq!(to_vec(&reply).unwrap(), text);
        assert_eq!(rmp_serde::to_vec(&reply).unwrap(), body);
        self.calls += 1;
        reply
    }
}
