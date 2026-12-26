use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    env,
    io::{Read, Write},
    process::{Child, Command, Stdio},
};

pub struct Wire {
    child: Child,
    pub calls: usize,
}

impl Wire {
    pub fn open(env_key: &str) -> Self {
        let dir = env::temp_dir();
        let child = Command::new(env::var_os(env_key).unwrap())
            .current_dir(&dir)
            .env_clear()
            .env("HOME", &dir)
            .env("TMPDIR", &dir)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        Self { child, calls: 0 }
    }

    pub fn ask(&mut self, query: Value) -> Value {
        let bytes = rmp_serde::to_vec(&query).unwrap();
        let input = self.child.stdin.as_mut().unwrap();
        input
            .write_all(&u32::try_from(bytes.len()).unwrap().to_le_bytes())
            .unwrap();
        input.write_all(&bytes).unwrap();
        let output = self.child.stdout.as_mut().unwrap();
        let mut size = [0; 4];
        output.read_exact(&mut size).unwrap();
        let n = u32::from_le_bytes(size) as usize;
        assert!(n > 0 && n <= 1 << 22);
        let mut buf = vec![0; n];
        output.read_exact(&mut buf).unwrap();
        let reply: Value = rmp_serde::from_slice(&buf).unwrap();
        assert_eq!(rmp_serde::to_vec(&reply).unwrap(), buf);
        self.calls += 1;
        reply
    }

    pub fn run(&mut self, ticket: &Value, program: &Value, args: &Value) -> Value {
        self.ask(json!([46, ticket[1], program, args]))
    }
}

impl Drop for Wire {
    fn drop(&mut self) {
        drop(self.child.stdin.take());
        if std::thread::panicking() {
            let _ = self.child.kill();
            let _ = self.child.wait();
            return;
        }
        let status = self.child.wait().unwrap();
        let mut extra = vec![];
        self.child
            .stdout
            .take()
            .unwrap()
            .read_to_end(&mut extra)
            .unwrap();
        self.child
            .stderr
            .take()
            .unwrap()
            .read_to_end(&mut extra)
            .unwrap();
        assert!(status.success() && extra.is_empty(), "{extra:?}");
    }
}

pub fn sha(bytes: &[u8]) -> String {
    hex::encode(Sha256::digest(bytes))
}

pub struct Pair {
    pub old: Wire,
    pub now: Wire,
    table: Value,
}

impl Pair {
    pub fn new() -> Self {
        let mut old = Wire::open("Z_PRIOR");
        let mut now = Wire::open("Z_CURRENT");
        let base = old.ask(json!([44]));
        assert_eq!(base, now.ask(json!([44])));
        let table: Value =
            serde_json::from_slice(include_bytes!("../../../streams/target.json")).unwrap();
        assert_eq!(base, json!([44, table]));
        Self { old, now, table }
    }

    pub fn pin(&self, program: &Value) -> String {
        sha(&serde_json::to_vec(&json!([1, self.table, program])).unwrap())
    }

    pub fn compile(&mut self, program: &Value) -> Value {
        let reply = self.now.ask(json!([45, program]));
        if program[0] == 1 {
            assert_eq!(self.old.ask(json!([45, program])), reply);
        }
        if reply[0] == 45 {
            assert_eq!(reply[1], self.pin(program));
        }
        reply
    }
}
