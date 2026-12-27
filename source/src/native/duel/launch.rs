use super::{SCOPE, meter, pipe};
use crate::{Result, hash};
use std::{
    fs,
    io::{Read, Write},
    os::unix::fs::DirBuilderExt,
    path::Path,
    process::{Command, ExitStatus, Stdio},
    thread,
    time::{Instant, SystemTime, UNIX_EPOCH},
};

pub(super) struct Output {
    pub status: ExitStatus,
    pub stdout: Vec<u8>,
    pub stderr: Vec<u8>,
    pub costs: [u64; 2],
}

pub(super) fn fresh(seed: &[u8]) -> Result<super::Session> {
    let dir = std::env::temp_dir().canonicalize()?.join(format!(
        "zyme-pair-{}-{}",
        std::process::id(),
        SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos()
    ));
    fs::DirBuilder::new().mode(0o700).create(&dir)?;
    let temp = super::Session(dir);
    fs::write(temp.0.join("market.deals"), seed)?;
    fs::write(temp.0.join("market.needs"), b"")?;
    Ok(temp)
}

pub(super) fn image(root: &Path, expected: &[u8]) -> Result<()> {
    for (file, bytes) in [("market.deals", expected), ("market.needs", &[][..])] {
        let path = root.join(file);
        let meta = fs::symlink_metadata(&path)?;
        if !meta.is_file() || meta.len() != bytes.len() as u64 || fs::read(path)? != bytes {
            return Err("pair_image".into());
        }
    }
    Ok(())
}

fn capture(mut cmd: Command, root: &Path, input: &[u8], limit: usize) -> Result<Output> {
    cmd.env_clear()
        .current_dir(root)
        .env("PATH", "/usr/bin:/bin")
        .env("LC_ALL", "C")
        .env("HOME", root)
        .env("TMPDIR", root)
        .env("LINES_KEYS", root.join("keys"))
        .env("LINES_CACHE", root.join("cache"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let start = Instant::now();
    let mut child = cmd.spawn()?;
    let (Some(mut stdin), Some(stdout), Some(stderr)) =
        (child.stdin.take(), child.stdout.take(), child.stderr.take())
    else {
        let _ = child.kill();
        let _ = child.wait();
        return Err("pair_stdio".into());
    };
    thread::scope(|scope| {
        let errors = scope.spawn(move || {
            let mut v = Vec::new();
            stderr.take(8193).read_to_end(&mut v)?;
            Ok::<_, std::io::Error>(v)
        });
        let send = scope.spawn(move || stdin.write_all(input));
        let received = pipe::receive(stdout, limit);
        if received.is_err() {
            let _ = child.kill();
        }
        let wait = meter::wait(&mut child);
        let elapsed = u64::try_from(start.elapsed().as_nanos())?;
        let (status, peak) = wait?;
        let stdout = received?;
        let stderr = errors.join().map_err(|_| "pair_errors")??;
        let sent = send.join().map_err(|_| "pair_stdin")?;
        if status.success() {
            sent?;
        }
        if stderr.len() > 8192 || elapsed == 0 || status.code().is_none() {
            return Err("pair_exit".into());
        }
        Ok(Output {
            status,
            stdout,
            stderr,
            costs: [elapsed, peak],
        })
    })
}

fn scoped(bin: &Path, mode: u8, root: &Path, revision: &str, scope: &[u64; 10]) -> Command {
    let mut cmd = Command::new(bin);
    cmd.arg(mode.to_string())
        .arg(root)
        .arg(revision)
        .args(scope.map(|n| n.to_string()));
    cmd
}

pub(super) fn write(
    bin: &Path,
    mode: u8,
    root: &Path,
    revision: &str,
    scope: &[u64; 10],
    input: &[u8],
) -> Result<(bool, Vec<u8>, Vec<u8>)> {
    let out = capture(scoped(bin, mode, root, revision, scope), root, input, 1024)?;
    if !matches!(out.status.code(), Some(0 | 1)) {
        return Err("pair_control_exit".into());
    }
    Ok((out.status.success(), out.stdout, out.stderr))
}

pub(super) fn run(bin: &Path, mode: u8, root: &Path, input: &[u8], limit: usize) -> Result<Output> {
    let cmd = match mode {
        0 | 1 => {
            let mut cmd = Command::new(bin);
            cmd.arg(root)
                .arg(if mode == 0 { "add" } else { "snapshot" })
                .arg("-");
            cmd
        }
        70 | 72 => scoped(bin, mode, root, &hash(b""), &SCOPE),
        71 | 73 => {
            let mut cmd = Command::new(bin);
            cmd.arg(mode.to_string()).arg(root);
            cmd
        }
        _ => return Err("pair_mode".into()),
    };
    capture(cmd, root, input, limit)
}
