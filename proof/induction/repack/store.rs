use crate::batch::View;
use serde_json::{Value, from_slice, json};
use std::{
    env, fs,
    io::{BufRead, BufReader, Write},
    path::PathBuf,
    process::{Child, ChildStdout, Command, Stdio},
};

pub(super) struct Store {
    process: Child,
    reply: BufReader<ChildStdout>,
    file: PathBuf,
}

impl Store {
    pub(super) fn open(label: &str) -> Self {
        let tmp = env::temp_dir();
        let dir = tmp.join(label);
        fs::create_dir(&dir).unwrap();
        let mut process = Command::new(env::var_os("REPLAY").unwrap())
            .arg("3")
            .current_dir(&dir)
            .env_clear()
            .env("TMPDIR", &tmp)
            .env("HOME", &dir)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let reply = BufReader::new(process.stdout.take().unwrap());
        Self {
            process,
            reply,
            file: dir.join("market.deals"),
        }
    }

    pub(super) fn submit(&mut self, packet: &Value) -> Value {
        let input = self.process.stdin.as_mut().unwrap();
        writeln!(input, "{packet}").unwrap();
        input.flush().unwrap();
        let mut line = Vec::new();
        assert!(self.reply.read_until(b'\n', &mut line).unwrap() > 0);
        from_slice(&line).unwrap()
    }

    pub(super) fn verify(&self, data: &[u8]) {
        assert_eq!(fs::read(&self.file).unwrap(), data);
    }
}

impl Drop for Store {
    fn drop(&mut self) {
        drop(self.process.stdin.take());
        if std::thread::panicking() {
            let _ = self.process.kill();
            let _ = self.process.wait();
        } else {
            assert!(self.reply.fill_buf().unwrap().is_empty());
            assert!(self.process.wait().unwrap().success());
        }
    }
}

pub(super) fn adapt(packet: &Value) -> Value {
    let q = json!([[0, []], [1, [b"alpha"]], [1, [b"beta"]]]);
    if packet[0] == 46 {
        json!([packet[1], packet[2], packet[3], q])
    } else {
        json!([packet[1], [58, packet[2]], packet[3][1], q])
    }
}

pub(super) fn verify_reads(rows: &Value, [fa, ea, fb, eb, ff, ef, w]: View, issued: u64) {
    let people = fa + ea + fb + eb;
    assert_eq!(people + ff + ef + w, issued);
    assert_eq!(
        rows[0],
        json!({"adds_up":true,"issued":issued,"places":{
        "people":people,"held":0,"expired":0,"fees":ff+ef,"withdrawn":w}})
    );
    for (i, who, free, earned) in [(1, "alpha", fa, ea), (2, "beta", fb, eb)] {
        assert_eq!(
            rows[i],
            json!({"who":who,"has":free+earned,
            "can_withdraw":(free>0).then_some(earned),"today":0,"held":[]})
        );
    }
}
