#[path = "../src/native/duel/meter.rs"]
mod meter;
#[path = "../src/native/pipe.rs"]
mod pipe;
#[path = "../src/record.rs"]
mod record;
#[path = "../src/native/duel/review/execute.rs"]
mod recover;
#[path = "../src/native/duel/phase/matrix/wire.rs"]
mod wire;
use serde_json::Value;
use sha2::{Digest, Sha256};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

fn hash(bytes: &[u8]) -> String {
    hex::encode(Sha256::digest(bytes))
}

use std::{
    env,
    io::{self, Write},
    path::Path,
    process::Command,
    time::Instant,
};

fn digest(value: &std::ffi::OsStr) -> bool {
    value.to_str().is_some_and(|s| {
        s.len() == 64
            && s.bytes()
                .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
    })
}

fn within(arg: &std::ffi::OsStr, max: u64) -> bool {
    arg.to_str()
        .is_some_and(|s| s.parse::<u64>().is_ok_and(|v| (1..=max).contains(&v)))
}
fn windows(join: bool, args: &[std::ffi::OsString]) -> bool {
    let bounds = if join {
        let Some((n, rest)) = args.split_first() else {
            return false;
        };
        if !within(n, 1024) || matches!(n.as_encoded_bytes().first(), Some(b'0' | b'+')) {
            return false;
        }
        rest
    } else {
        args
    };
    let [tag, head, size, answer, mask, lo, hi, positions] = bounds else {
        return false;
    };
    digest(tag)
        && digest(head)
        && mask == "1"
        && lo == "0"
        && hi == "9"
        && within(size, 67108864)
        && within(answer, 4194304)
        && within(positions, 33554432)
}
#[test]
fn group_count_is_separate_from_the_position_grant() {
    let pin = "00".repeat(32);
    let args =
        ["16", &pin, &pin, "81", "100", "1", "0", "9", "33554432"].map(std::ffi::OsString::from);
    assert!(windows(true, &args) && windows(false, &args[1..]));
    assert!(!windows(false, &args) && !windows(true, &args[1..]));
    for (i, x) in [
        (0, "0"),
        (0, "+1"),
        (0, "01"),
        (0, "1025"),
        (2, "bad"),
        (3, "67108865"),
        (4, "4194305"),
        (5, "7"),
        (6, "1"),
        (7, "10"),
        (8, "33554433"),
    ] {
        let mut bad = args.clone();
        bad[i] = x.into();
        assert!(!windows(true, &bad));
    }
}
fn phases(bytes: &[u8]) -> bool {
    let Some(row) = bytes.split(|&v| v == 10).nth(1) else {
        return false;
    };
    let Ok(value) = serde_json::from_slice::<Value>(row) else {
        return false;
    };
    let args = &value["params"]["arguments"];
    args["windows"].is_array() && args["ids"].is_object() && wire::request(args) == bytes
}

fn main() -> io::Result<()> {
    let args: Vec<_> = env::args_os().skip(1).collect();
    let mut prepared = None;
    let mut cmd = match args.as_slice() {
        [op] if !cfg!(debug_assertions) && op == "144" => {
            let mut c = Command::new(env::current_exe()?);
            c.arg("144").arg("0");
            c
        }
        [op, child] if !cfg!(debug_assertions) && op == "144" && child == "0" => {
            return wtn_zyme::book::fused::snapshot::stage::serve(
                io::stdin().lock(),
                io::BufWriter::new(io::stdout().lock()),
            )
            .map_err(|_| io::ErrorKind::InvalidData.into());
        }
        [op, repeats]
            if !cfg!(debug_assertions) && (op == "5" || op == "6" || op == "7" || op == "8") =>
        {
            let n = repeats
                .to_str()
                .and_then(|s| s.parse::<usize>().ok())
                .filter(|n| (1..=256).contains(n))
                .ok_or(io::ErrorKind::InvalidInput)?;
            if op == "6" || op == "8" {
                return resident(n, op == "8");
            }
            let mut c = Command::new(env::current_exe()?);
            c.arg(if op == "7" { "8" } else { "6" })
                .arg(repeats)
                .stderr(std::process::Stdio::piped());
            c
        }
        [op] if !cfg!(debug_assertions) && op == "3" => {
            let mut c = Command::new(env::current_exe()?);
            c.arg("4");
            c
        }
        [op] if !cfg!(debug_assertions) && op == "4" => return columns(),
        [op, bin, arm]
            if !cfg!(debug_assertions)
                && (op == "1" || op == "2")
                && Path::new(bin).is_absolute()
                && (arm == "0" || arm == "1") =>
        {
            if op == "2" {
                return recover::run(Path::new(bin), arm == "1")
                    .map_err(|_| io::ErrorKind::InvalidData.into());
            }
            let mut c = Command::new(env::current_exe()?);
            c.arg("2").arg(bin).arg(arm);
            c
        }
        [load] if load == "2" || load == "18" => {
            let n = if load == "2" { 2 } else { 18 };
            let mut bytes = vec![0u8; n << 20];
            for page in bytes.chunks_mut(4096) {
                page[0] = 1;
            }
            std::hint::black_box(&bytes);
            return Ok(());
        }
        [op, load] if op == "0" && (load == "2" || load == "18") => {
            let mut c = Command::new(env::current_exe()?);
            c.arg(load);
            c
        }
        [bin, params @ ..] if Path::new(bin).is_absolute() => {
            let root = env::current_dir()?;
            let valid = match params {
                [dir, op] if dir == root.as_os_str() && op == "mcp" => true,
                [dir, cmd, tail] if dir == root.as_os_str() => {
                    (cmd == "add" || cmd == "snapshot") && tail == "-"
                }
                [op, dir] if dir == root.as_os_str() => {
                    op.to_str().is_some_and(|s| meter::SNAPSHOTS.contains(&s))
                }
                [op, dir, tag, lo, hi]
                    if (op == "112" || op == "125") && dir == root.as_os_str() =>
                {
                    digest(tag) && lo == "0" && hi == "65535"
                }
                [op, dir, rev, source, lo, hi, positions, bytes]
                    if (op == "138" || op == "140") && dir == root.as_os_str() =>
                {
                    digest(rev)
                        && digest(source)
                        && lo == "0"
                        && hi == "65535"
                        && ((op == "138" && positions == "33554432")
                            || (op == "140" && positions == "98304"))
                        && bytes == "1048576"
                }
                [op, dir, tag, lo, hi, positions, bytes]
                    if (op == "126" || op == "127" || op == "130" || op == "135")
                        && dir == root.as_os_str() =>
                {
                    digest(tag)
                        && lo == "0"
                        && hi == "65535"
                        && positions == "33554432"
                        && bytes == "1048576"
                }
                [op, dir, tag, head, size, answer, mask, lo, hi]
                    if (op == "120" || op == "121") && dir == root.as_os_str() =>
                {
                    digest(tag)
                        && digest(head)
                        && mask == "7"
                        && lo == "0"
                        && hi == "8"
                        && within(size, u64::MAX)
                        && within(answer, u64::MAX)
                }
                [op, dir, rest @ ..]
                    if matches!(op.to_str(), Some("120" | "121" | "146"))
                        && dir == root.as_os_str() =>
                {
                    windows(op == "146", rest)
                }
                [op, dir, tag, cap] if op == "117" && dir == root.as_os_str() => {
                    digest(tag) && cap.to_str().is_some_and(|s| s.parse::<u64>().is_ok())
                }
                [op, dir, tag] if op == "103" && dir == root.as_os_str() => digest(tag),
                [
                    op,
                    dir,
                    rev,
                    seal,
                    approved,
                    verbs,
                    rows,
                    bytes,
                    reads,
                    lo,
                    hi,
                    post @ ..,
                ] if matches!(
                    op.to_str(),
                    Some("114" | "128" | "131" | "136" | "142" | "145")
                ) && dir == root.as_os_str() =>
                {
                    let valid = match post {
                        [] => op == "114",
                        [positions, view, ticket] => {
                            op == "145"
                                && digest(ticket)
                                && within(positions, 98304)
                                && within(view, 393_216)
                        }
                        [positions, view] if op != "145" => {
                            op != "114" && within(positions, 33_554_432) && within(view, 393_216)
                        }
                        _ => false,
                    };
                    valid
                        && digest(rev)
                        && digest(seal)
                        && digest(approved)
                        && [verbs, rows, bytes, reads, lo, hi]
                            .iter()
                            .all(|arg| arg.to_str().is_some_and(|s| s.parse::<u64>().is_ok()))
                }
                [op, dir, rev, seal, scope @ ..]
                    if dir == root.as_os_str() && (op == "76" || op == "104" || op == "113") =>
                {
                    scope.len() == 10 && digest(rev) && digest(seal)
                }
                [op, dir, _, scope @ ..] if dir == root.as_os_str() => {
                    (op == "70" || op == "72") && scope.len() == 10
                }
                _ => false,
            };
            if !valid {
                return Err(io::ErrorKind::InvalidInput.into());
            }
            let mut c = Command::new(bin);
            if params[0] == "135" || params.get(1).is_some_and(|s| s == "mcp") {
                let input = pipe::receive(io::stdin().lock(), 16384)
                    .map_err(|_| io::ErrorKind::InvalidData)?;
                if params[0] != "135" && !phases(&input) {
                    return Err(io::ErrorKind::InvalidInput.into());
                }
                prepared = Some(input);
                c.stdin(std::process::Stdio::piped());
            }
            c.args(params);
            c
        }
        _ => return Err(io::ErrorKind::InvalidInput.into()),
    };
    let start = Instant::now();
    let mut child = cmd.spawn()?;
    if let Some(data) = prepared {
        let sent = child
            .stdin
            .take()
            .ok_or(io::ErrorKind::InvalidData)?
            .write_all(&data);
        if let Err(e) = sent {
            let _ = meter::wait(&mut child);
            return Err(e);
        }
    }
    let inside = child
        .stderr
        .take()
        .map(|r| pipe::receive(r, 8).map_err(|_| io::ErrorKind::InvalidData));
    let (status, peak) = meter::wait(&mut child)?;
    let elapsed =
        u64::try_from(start.elapsed().as_nanos()).map_err(|_| io::ErrorKind::InvalidData)?;
    if !status.success() || elapsed == 0 {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let time = if let Some(frame) = inside {
        let inner = u64::from_le_bytes(frame?.try_into().map_err(|_| io::ErrorKind::InvalidData)?);
        if inner == 0 || inner > elapsed {
            return Err(io::ErrorKind::InvalidData.into());
        }
        inner
    } else {
        elapsed
    };
    io::stderr().write_all(&[time.to_le_bytes(), peak.to_le_bytes()].concat())
}

fn resident(repeats: usize, retained: bool) -> io::Result<()> {
    use wtn_zyme::Agent;
    let bytes =
        pipe::receive(io::stdin().lock(), 8 << 20).map_err(|_| io::ErrorKind::InvalidData)?;
    let data = bytes
        .strip_suffix(b"\n")
        .ok_or(io::ErrorKind::InvalidInput)?;
    let run = |row: &[u8]| {
        if retained {
            return Agent::stream_preview_group(row, false).ok_or(io::ErrorKind::InvalidData);
        }
        Agent::stream_bundle(row)
            .or_else(|| Agent::stream_columns(row))
            .ok_or(io::ErrorKind::InvalidData)
    };
    let mut pages = Vec::new();
    let mut left = 8 << 20;
    for row in data.split(|b| *b == 10) {
        if pages.len() == 512 {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        let answer = run(row)?;
        left = usize::checked_sub(left, answer.len() + 1).ok_or(io::ErrorKind::InvalidData)?;
        pages.push((row, answer));
    }
    if bytes.len().saturating_mul(repeats) > 32 << 20 || ((8 << 20) - left) * repeats > 32 << 20 {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let start = Instant::now();
    for _ in 0..repeats {
        for (row, want) in &pages {
            if run(std::hint::black_box(row))? != *want {
                return Err(io::ErrorKind::InvalidData.into());
            }
        }
    }
    let ns = u64::try_from(start.elapsed().as_nanos()).map_err(|_| io::ErrorKind::InvalidData)?;
    io::stderr().write_all(&ns.to_le_bytes())?;
    let mut out = io::BufWriter::new(io::stdout().lock());
    for (_, answer) in pages {
        out.write_all(&answer)?;
        out.write_all(b"\n")?;
    }
    out.flush()
}

fn columns() -> io::Result<()> {
    use wtn_zyme::Agent;
    let bytes =
        pipe::receive(io::stdin().lock(), 8 << 20).map_err(|_| io::ErrorKind::InvalidData)?;
    let data = bytes
        .strip_suffix(b"\n")
        .ok_or(io::ErrorKind::InvalidInput)?;
    let mut out = io::BufWriter::new(io::stdout().lock());
    for (i, row) in data.split(|b| *b == 10).enumerate() {
        if i >= 512 {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        let result = Agent::stream_bundle(row)
            .or_else(|| Agent::stream_columns(row))
            .ok_or(io::ErrorKind::InvalidData)?;
        out.write_all(&result)?;
        out.write_all(b"\n")?;
    }
    out.flush()
}

#[test]
fn fixed_read_rejects_extra_frames_and_changed_method() {
    let frame = wire::request(&serde_json::json!({"ids":{},"windows":[]}));
    assert!(phases(&frame));
    assert!(!phases(&[&frame[..], &frame].concat()));
    let altered = String::from_utf8(frame).unwrap().replace("phases", "other");
    assert!(!phases(altered.as_bytes()));
}
