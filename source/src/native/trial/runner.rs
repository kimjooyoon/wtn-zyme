use crate::{Result, Value, record::record};
use std::{
    env, fs,
    io::{Read, Write},
    os::unix::fs::{DirBuilderExt, MetadataExt},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::atomic::{AtomicU64, Ordering},
    thread,
    time::{SystemTime, UNIX_EPOCH},
};
use wtn_zyme::Agent;

const TOTAL: usize = 1 << 20;
const ROWS: usize = 1024;
const INPUT: usize = Agent::TRIAL_FRAME_BYTES[0];
const OUTPUT: usize = Agent::TRIAL_FRAME_BYTES[1];

fn frames(raw: &[u8], limit: usize) -> Result<Vec<Value>> {
    if raw.len() > TOTAL {
        return Err("trial_size".into());
    }
    let body = raw.strip_suffix(b"\n").ok_or("trial_lf")?;
    let mut rows = Vec::new();
    for row in body.split(|&b| b == b'\n') {
        if rows.len() == ROWS || row.is_empty() || row.len() >= limit || row.contains(&b'\r') {
            return Err("trial_frame".into());
        }
        let value = record(row)?;
        if !value.is_object() {
            return Err("trial_object".into());
        }
        rows.push(value);
    }
    Ok(rows)
}

fn responses(input: &[Value], raw: &[u8]) -> Result<Vec<Value>> {
    let rows = frames(raw, OUTPUT)?;
    let requests = input.iter().filter_map(|p| p.get("id")).map(Some);
    if !rows.iter().map(|p| p.get("id")).eq(requests) {
        return Err("trial_reply_order".into());
    }
    Ok(rows)
}

struct Scratch {
    path: PathBuf,
    id: (u64, u64),
    removed: bool,
}

impl Scratch {
    fn new() -> Result<Self> {
        static SERIAL: AtomicU64 = AtomicU64::new(0);
        let pid = std::process::id();
        let now = SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos();
        let serial = SERIAL.fetch_add(1, Ordering::Relaxed);
        let path = env::temp_dir()
            .canonicalize()?
            .join(format!("zyme-trial-{pid}-{now}-{serial}"));
        fs::DirBuilder::new().mode(0o700).create(&path)?;
        let meta = match path.symlink_metadata() {
            Ok(m) if m.is_dir() => m,
            _ => {
                let _ = fs::remove_dir(&path);
                return Err("trial_scratch".into());
            }
        };
        let scratch = Self {
            path,
            id: (meta.dev(), meta.ino()),
            removed: false,
        };
        if meta.mode() & 0o777 != 0o700 || fs::read_dir(&scratch.path)?.next().is_some() {
            return Err("trial_scratch".into());
        }
        Ok(scratch)
    }

    fn owned(&self) -> bool {
        self.path
            .symlink_metadata()
            .is_ok_and(|m| m.is_dir() && (m.dev(), m.ino()) == self.id)
    }

    fn finish(mut self) -> Result<()> {
        if !self.owned()
            || self.path.symlink_metadata()?.mode() & 0o777 != 0o700
            || fs::read_dir(&self.path)?.next().is_some()
        {
            return Err("trial_side_effect".into());
        }
        fs::remove_dir(&self.path)?;
        self.removed = true;
        Ok(())
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        if !self.removed && self.owned() {
            let _ = fs::remove_dir_all(&self.path);
        }
    }
}

fn exchange(input: &[u8], dir: &Path) -> Result<Vec<u8>> {
    let binary = env::current_dir()?
        .canonicalize()?
        .join("target/debug/examples/wtn-zyme-trial");
    if binary.canonicalize()? != binary || !binary.symlink_metadata()?.is_file() {
        return Err("trial_binary".into());
    }
    let mut child = Command::new(binary)
        .env_clear()
        .current_dir(dir)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    let (Some(mut stdin), Some(stdout), Some(mut stderr)) =
        (child.stdin.take(), child.stdout.take(), child.stderr.take())
    else {
        let _ = child.kill();
        let _ = child.wait();
        return Err("trial_pipes".into());
    };
    thread::scope(|scope| {
        let errors = scope.spawn(move || stderr.read(&mut [0_u8; 1]));
        let writer = scope.spawn(move || stdin.write_all(input));
        let mut bytes = Vec::new();
        let received = stdout.take(TOTAL as u64 + 1).read_to_end(&mut bytes);
        if received.is_err() || bytes.len() > TOTAL {
            let _ = child.kill();
        }
        let status = child.wait();
        let sent = writer.join().map_err(|_| "trial_stdin")?;
        let error = errors.join().map_err(|_| "trial_stderr")?;
        if received? > TOTAL || !status?.success() || error? != 0 {
            return Err("trial_process".into());
        }
        sent?;
        Ok(bytes)
    })
}

pub(super) fn run(input: &[u8]) -> Result<Vec<Value>> {
    let requests = frames(input, INPUT)?;
    let scratch = Scratch::new()?;
    let output = exchange(input, &scratch.path);
    scratch.finish()?;
    responses(&requests, &output?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_invalid_records_and_duplicate_keys() {
        for raw in [
            b"".as_slice(),
            b"{}",
            b"{}\r\n",
            b"{}\n\n",
            b"[]\n",
            b"{}{}\n",
            b"{\xff}\n",
            b"{\"id\":1,\"id\":2}\n",
            b"{\"result\":{\"id\":1,\"\\u0069d\":2}}\n",
        ] {
            assert!(frames(raw, INPUT).is_err());
        }
    }

    #[test]
    fn frame_budget_includes_lf() {
        assert!(frames(b"{}\n", 3).is_ok());
        assert!(frames(b"{}\n", 2).is_err());
        assert!(frames(&b"{}\n".repeat(ROWS), INPUT).is_ok());
        assert!(frames(&b"{}\n".repeat(ROWS + 1), INPUT).is_err());
        let mut frame = b"{\"s\":\"".to_vec();
        frame.resize(INPUT - 3, b'x');
        frame.extend_from_slice(b"\"}\n");
        let mut full = frame.repeat(TOTAL / INPUT);
        assert_eq!(frames(&full, INPUT).unwrap().len(), TOTAL / INPUT);
        full.extend_from_slice(b"{}\n");
        assert!(frames(&full, INPUT).is_err());
    }

    #[test]
    fn preserves_repeated_ids_and_skips_notifications() -> Result<()> {
        let input = frames(b"{\"id\":0}\n{}\n{\"id\":1}\n{\"id\":1}\n", INPUT)?;
        let correct = b"{\"id\":0}\n{\"id\":1}\n{\"id\":1}\n";
        assert_eq!(responses(&input, correct)?.len(), 3);
        assert!(responses(&input, b"{\"id\":1}\n{\"id\":0}\n{\"id\":1}\n").is_err());
        assert!(responses(&input, b"{\"id\":0}\n{\"id\":1}\n").is_err());
        assert!(responses(&input, b"{\"id\":0}\n{}\n{\"id\":1}\n{\"id\":1}\n").is_err());
        Ok(())
    }
}
