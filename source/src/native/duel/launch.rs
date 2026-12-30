use super::{SCOPE, meter, pipe};
use crate::{Result, hash};
use std::{
    fs,
    io::{Read, Write},
    os::unix::fs::DirBuilderExt,
    path::{Path, PathBuf},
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

pub(super) fn path(key: &str) -> Result<PathBuf> {
    let path = PathBuf::from(std::env::var_os(key).ok_or("pair_bin")?).canonicalize()?;
    super::check(path.is_file(), "pair_path")?;
    Ok(path)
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

pub(super) fn capture(cmd: Command, root: &Path, input: &[u8], limit: usize) -> Result<Output> {
    stream(cmd, root, &[input], limit)
}

fn stream(mut cmd: Command, root: &Path, parts: &[&[u8]], limit: usize) -> Result<Output> {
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
        let send = scope.spawn(move || parts.iter().try_for_each(|p| stdin.write_all(p)));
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

pub(super) fn scoped(
    bin: &Path,
    mode: u8,
    root: &Path,
    revision: &str,
    scope: &[u64; 10],
) -> Command {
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

pub(super) fn command(bin: &Path, mode: u8, root: &Path) -> Result<Command> {
    let op = mode.to_string();
    let cmd = match mode {
        0 | 1 => {
            let mut cmd = Command::new(bin);
            cmd.arg(root)
                .arg(if mode == 0 { "add" } else { "snapshot" })
                .arg("-");
            cmd
        }
        70 | 72 => scoped(bin, mode, root, &hash(b""), &SCOPE),
        _ if meter::SNAPSHOTS.contains(&op.as_str()) => {
            let mut cmd = Command::new(bin);
            cmd.arg(op).arg(root);
            cmd
        }
        _ => return Err("pair_mode".into()),
    };
    Ok(cmd)
}

pub(super) fn run(bin: &Path, mode: u8, root: &Path, input: &[u8], limit: usize) -> Result<Output> {
    capture(command(bin, mode, root)?, root, input, limit)
}

fn reading(raw: &[u8], outer: u64) -> Result<[u64; 2]> {
    let [time, rss] =
        <&[[u8; 8]; 2]>::try_from(raw.as_chunks::<8>().0).map_err(|_| "pair_meter_frame")?;
    let ns = u64::from_le_bytes(*time);
    let peak = u64::from_le_bytes(*rss);
    if raw.len() != 16 || ns == 0 || ns > outer || peak == 0 {
        return Err("pair_meter_data".into());
    }
    Ok([ns, peak])
}

pub(super) fn isolated(cmd: Command, root: &Path, bytes: &[u8], max: usize) -> Result<Output> {
    measured_parts(cmd, root, &[bytes], max)
}

pub(super) fn measured_parts(
    cmd: Command,
    root: &Path,
    parts: &[&[u8]],
    max: usize,
) -> Result<Output> {
    let mut out = stream(cmd, root, parts, max)?;
    if !out.status.success() {
        return Err("pair_meter_exit".into());
    }
    out.costs = reading(&out.stderr, out.costs[0])?;
    out.stderr.clear();
    Ok(out)
}

pub(super) fn probe(meter: &Path) -> Result<[u64; 2]> {
    let root = fresh(b"")?;
    let sample = |size: &str| -> Result<u64> {
        let mut cmd = Command::new(meter);
        cmd.args(["0", size]);
        Ok(isolated(cmd, &root.0, &[], 0)?.costs[1])
    };
    let pair = [sample("2")?, sample("18")?];
    image(&root.0, b"")?;
    super::check(
        pair[1].saturating_sub(pair[0]) >= 8 << 20,
        "pair_meter_floor",
    )?;
    Ok(pair)
}

pub(super) fn measured(
    bin: &Path,
    mode: u8,
    root: &Path,
    bytes: &[u8],
    max: usize,
) -> Result<Output> {
    let child = command(bin, mode, root)?;
    via(&super::path("ZYME_METER")?, child, root, bytes, max)
        .map_err(|e| format!("{e}/{mode}").into())
}

pub(super) fn via(
    meter: &Path,
    child: Command,
    root: &Path,
    bytes: &[u8],
    max: usize,
) -> Result<Output> {
    let mut cmd = Command::new(meter);
    cmd.arg(child.get_program()).args(child.get_args());
    isolated(cmd, root, bytes, max)
}

#[test]
fn snapshot_commands_share_the_meter_allowlist() {
    let bin = Path::new("/bridge");
    let dir = Path::new("/synthetic");
    for mode in [71, 73, 75] {
        let cmd = command(bin, mode, dir).unwrap();
        let op = mode.to_string();
        assert!(
            cmd.get_args()
                .eq([std::ffi::OsStr::new(&op), dir.as_os_str()])
        );
    }
    for mode in [69, 74, 76, 77, 255] {
        assert!(command(bin, mode, dir).is_err());
    }
}

#[test]
fn inner_time_cannot_exceed_the_parent_or_include_stderr() {
    let mut b = [91u64.to_le_bytes(), 4096u64.to_le_bytes()].concat();
    assert_eq!(reading(&b, 93).unwrap(), [91, 4096]);
    assert!(reading(&b, 90).is_err());
    assert!(reading(&b[..15], 93).is_err());
    assert!(reading(&[0; 16], 93).is_err());
    b.push(10);
    assert!(reading(&b, 93).is_err());
}

pub(super) fn original(bin: &Path, seed: &[u8], task: &super::Task) -> Result<[[u64; 2]; 2]> {
    let delta = task.batch.strip_prefix(seed).ok_or("pair_prefix")?;
    let dir = fresh(seed)?;
    let mut costs = [[0; 2]; 2];
    for (i, (input, expected)) in [(delta, &task.ack), (task.reads.as_slice(), &task.answers)]
        .into_iter()
        .enumerate()
    {
        let result = measured(bin, i as u8, &dir.0, input, expected.len())?;
        image(&dir.0, &task.batch)?;
        super::check(result.stdout == *expected, "fused_reference")?;
        costs[i] = result.costs;
    }
    Ok(costs)
}
