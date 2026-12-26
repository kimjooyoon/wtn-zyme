use super::*;
use sha2::{Digest, Sha256};
use std::{
    fmt::Write as _,
    io::Write as _,
    path::PathBuf,
    process::{Command, Output, Stdio},
};

fn statements(events: &[Event]) -> String {
    let mut body = String::new();
    for &[op, a, b, n] in events {
        match op {
            2 => writeln!(body, "deposit a{a} {n}"),
            3 => writeln!(body, "grant a{a} {n}"),
            4 => writeln!(body, "withdraw a{a} {n}"),
            5 => writeln!(body, "offer c{b} a{a} {n}"),
            6 => writeln!(body, "cancel c{b} a{a}"),
            7 => writeln!(body, "pay a{a} a{b} {n}"),
            _ => unreachable!(),
        }
        .unwrap()
    }
    body
}

pub struct Host {
    path: PathBuf,
    mode: u8,
}

impl Host {
    pub fn new(mode: u8) -> Self {
        let path = PathBuf::from(env::var_os("MATCH_ROOT").unwrap()).join(mode.to_string());
        fs::create_dir(&path).unwrap();
        fs::File::create_new(path.join("market.deals")).unwrap();
        Self { path, mode }
    }

    fn execute(&self, write: Option<(&[Event], Access)>, body: &str) -> Output {
        let mut command = Command::new(env::var_os("MATCH_HOST").unwrap());
        command
            .arg((self.mode + u8::from(write.is_none())).to_string())
            .arg(&self.path);
        if let Some((rev, access)) = write {
            command
                .arg(hex::encode(Sha256::digest(statements(rev))))
                .args(access.map(|n| n.to_string()));
        }
        let mut child = command
            .env("LINES_KEYS", self.path.join("keys"))
            .env("LINES_CACHE", self.path.join("cache"))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        child
            .stdin
            .take()
            .unwrap()
            .write_all(body.as_bytes())
            .unwrap();
        child.wait_with_output().unwrap()
    }

    fn disk(&self, log: &[Event]) {
        let bytes = fs::read(self.path.join("market.deals")).unwrap();
        assert_eq!(bytes, statements(log).as_bytes());
    }

    fn append(
        &self,
        log: &[Event],
        rev: &[Event],
        a: Access,
        es: &[Event],
    ) -> (Option<Fault>, Vec<u8>) {
        self.disk(log);
        let out = self.execute(Some((rev, a)), &statements(es));
        if out.status.success() {
            assert!(out.stderr.is_empty());
            assert_eq!(
                out.stdout,
                format!("{{\"added\":{}}}\n", es.len()).as_bytes()
            );
            self.disk(&[log, es].concat());
            (None, out.stdout)
        } else {
            assert_eq!(out.status.code(), Some(1));
            assert!(out.stdout.is_empty());
            let (tag, code, index): (i32, u32, usize) =
                serde_json::from_slice(&out.stderr).unwrap();
            assert_eq!(tag, -1);
            assert_eq!(out.stderr, format!("[-1,{code},{index}]\n").as_bytes());
            assert!([7, 18, 19, 26].contains(&code));
            self.disk(log);
            (Some((code, index)), out.stderr)
        }
    }

    fn read(&self, log: &[Event], ids: &[u16]) -> Vec<u8> {
        self.disk(log);
        let mut requests = String::new();
        for id in ids {
            writeln!(requests, "balance a{id}").unwrap();
        }
        let out = self.execute(None, &requests);
        self.disk(log);
        assert!(
            out.status.success() && out.stderr.is_empty(),
            "{:?}",
            out.stderr
        );
        assert!(out.stdout.ends_with(b"\n"));
        out.stdout
    }
}

pub fn write(
    hosts: &[Host; 2],
    log: &[Event],
    rev: &[Event],
    a: Access,
    es: &[Event],
) -> Option<Fault> {
    let first = hosts[0].append(log, rev, a, es);
    assert_eq!(first, hosts[1].append(log, rev, a, es));
    first.0
}

pub fn observe(hosts: &[Host; 2], log: &[Event], ids: &[u16], agent: &mut Agent) -> View {
    let bytes = hosts[0].read(log, ids);
    assert_eq!(bytes, hosts[1].read(log, ids));
    let mut requests = log.to_vec();
    requests.extend(ids.iter().map(|&who| [0, u64::from(who), 0, 0]));
    let reply = agent.request(&json!([38, requests])).unwrap();
    assert_eq!(reply[0], 38);
    let rows = reply[1].as_array().unwrap();
    assert_eq!(rows.len(), requests.len());
    assert!(rows.iter().all(|r| r[0] == 1));
    let totals: [u64; 3] = std::array::from_fn(|j| rows[log.len()][8 + j].as_u64().unwrap());
    let mut fields = Vec::new();
    for (i, line) in std::str::from_utf8(&bytes).unwrap().lines().enumerate() {
        let row: Value = serde_json::from_str(line).unwrap();
        assert_eq!(row["who"], format!("a{}", ids[i]));
        assert!(row["held"].is_array() && row["today"] == 0);
        let total = row["has"].as_u64().unwrap();
        let withdraw: Option<u64> = from_value(row.get("can_withdraw").unwrap().clone()).unwrap();
        let earned = withdraw.unwrap_or(total);
        let free = total.checked_sub(earned).unwrap();
        assert_eq!(withdraw.is_none(), free == 0);
        assert_eq!(
            rows[log.len() + i],
            json!([
                1, free, earned, 0, 0, 0, 0, 0, totals[0], totals[1], totals[2]
            ])
        );
        fields.push((total, withdraw));
    }
    assert_eq!(fields.len(), ids.len());
    View { fields, totals }
}
