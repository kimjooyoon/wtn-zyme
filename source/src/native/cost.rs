use super::duel::meter;
use crate::{Result, Value, json};
use std::{
    fs, io,
    os::unix::process::{CommandExt, ExitStatusExt},
    path::Path,
    process::{Child, Command, ExitStatus, Stdio},
    time::{Duration, Instant},
};

fn limited(child: &mut Child, deadline: std::time::Instant) -> io::Result<(ExitStatus, u64, bool)> {
    use std::io::{Error, ErrorKind};
    let mut expired = false;
    let (status, rss) = meter::collect(child.id(), |pid, status, usage| {
        loop {
            let got = unsafe { libc::wait4(pid, status, libc::WNOHANG, usage) };
            if got < 0 {
                return Err(Error::last_os_error());
            }
            if got != 0 {
                return Ok(got);
            }
            if Instant::now() >= deadline && !expired {
                expired = true;
                unsafe { libc::killpg(pid, libc::SIGKILL) };
                let _ = child.kill();
            }
            if deadline.elapsed() >= Duration::from_secs(2) {
                return Err(ErrorKind::TimedOut.into());
            }
            std::thread::sleep(Duration::from_millis(2));
        }
    })?;
    Ok((status, rss, expired))
}

mod queue;
#[cfg(test)]
mod tests;

const ROUTE: &str = "ci/route_test.sh";
const OBSERVE: &str = "ci/observe.sh";
const REFS: &str = "ci/refs.sh";
const SUMMARY: &str = "ci/summary.sh";
const REPORT: &str = "target/evidence/23.json";
const ROWS: &str = "target/evidence/22.jsonl";
const HISTORY: &str = "target/history/last.json";
const STEPS: [(&str, &str, u64, i32); 12] = [
    ("route", ROUTE, 120, 0),
    ("observe", OBSERVE, 10, 0),
    ("observe_failure", OBSERVE, 10, 19),
    ("failed_history", SUMMARY, 15, 0),
    ("first", SUMMARY, 15, 0),
    ("delta", SUMMARY, 15, 0),
    ("other_host", SUMMARY, 15, 0),
    ("cache_miss", REFS, 10, 0),
    ("cache_seal", REFS, 10, 0),
    ("cache_hit", REFS, 15, 0),
    ("cache_changed", REFS, 10, 0),
    ("linux", SUMMARY, 15, 0),
];

pub(super) fn plan() -> Value {
    json!([
        13,
        108,
        ["name", "exec", "limit_s", "expected_exit"],
        STEPS,
        ["index", "elapsed_ns", "peak_rss_B", "exit", "timeout"],
        ["route-check.json", "cost-test.json"],
        false
    ])
}

fn sample(cmd: &mut Command, i: usize, timeout: Duration) -> Result<Value> {
    let t = Instant::now();
    let mut child = cmd
        .process_group(0)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .env_remove("GH_TOKEN")
        .env_remove("GITHUB_TOKEN")
        .spawn()?;
    let (status, peak, late) = limited(&mut child, t + timeout)?;
    let code = status
        .code()
        .unwrap_or_else(|| 128 + status.signal().unwrap_or(0));
    Ok(json!([i, t.elapsed().as_nanos(), peak, code, late]))
}
fn ensure(ok: bool, why: &'static str) -> Result<()> {
    if ok { Ok(()) } else { Err(why.into()) }
}
fn run_step(rows: &mut Vec<Value>, i: usize) -> Result<()> {
    let (name, script, seconds, expected) = STEPS[i];
    let mut cmd = Command::new("/bin/sh");
    cmd.arg(script);
    cmd.env("GITHUB_RUN_ID", if i < 5 { "11" } else { "12" });
    match i {
        1 => {
            cmd.env("ZYME_PHASE", "true").args(["32", "compile"]);
        }
        2 => {
            cmd.env("ZYME_PHASE", "exit 19").args(["64", "tests"]);
        }
        8 => {
            cmd.arg("seal");
        }
        7 | 9 | 10 => {
            cmd.arg("check");
        }
        _ => {}
    }
    eprintln!("{}", json!([13, 108, "begin", i, name, seconds]));
    let row = sample(&mut cmd, i, Duration::from_secs(seconds))?;
    eprintln!("{}", json!([13, 108, "end", row]));
    ensure(row[4] == false, "cost_timeout")?;
    ensure(row[3] == expected, "cost_exit")?;
    rows.push(row);
    Ok(())
}

fn read(path: &str) -> Result<String> {
    ensure(fs::metadata(path)?.len() <= 1 << 20, "cost_size")?;
    Ok(fs::read_to_string(path)?)
}

fn require_lines(path: &str, words: &[&str]) -> Result<()> {
    let data = read(path)?;
    ensure(words.iter().all(|v| data.contains(v)), "cost_summary")
}

fn report() -> Result<Value> {
    Ok(serde_json::from_str(&read(REPORT)?)?)
}

fn fixture(target: &str, host: &str, second: bool) -> Result<()> {
    let cpu = json!([1, target, host, "15", "rust", 128, 16384]);
    fs::write("target/evidence/21.json", cpu.to_string())?;
    let (compile, tests, rss, elapsed, peak) = if second {
        (201, 110, 104857600, 3000000, 11000000)
    } else {
        (200, 100, 10485760, 2000000, 10000000)
    };
    let a = json!([32, "compile", 0, compile, 52428800]);
    let b = json!([64, "tests", 0, tests, rss]);
    fs::write(ROWS, format!("{a}\n{b}\n"))?;
    let scores = json!([
        5,
        false,
        [],
        [
            [0, 1, 1000000, elapsed, 1000, false],
            [0, 4, 9000000, peak, 1000, false],
            [0, 3, 4096, 8192, 1000, false]
        ]
    ]);
    fs::write("target/evidence/12.json", scores.to_string())?;
    Ok(())
}

fn observations(text: &str) -> Result<()> {
    let samples = text
        .lines()
        .map(serde_json::from_str::<Value>)
        .collect::<std::result::Result<Vec<_>, _>>()?;
    ensure(
        samples.len() == 2
            && samples.iter().enumerate().all(|(i, r)| {
                r[0] == [32, 64][i] && r[2] == [0, 19][i] && r[4].as_u64().is_some_and(|n| n > 0)
            }),
        "cost_observe",
    )
}

fn delta(row: &Value) -> Result<()> {
    let rank = json!([
        [[201, 32], [110, 64]],
        [[104857600, 64], [52428800, 32]],
        [[10, 64], [1, 32]],
        [[94371840, 64]]
    ]);
    ensure(row[1][0] == "11" && row[2][2] == rank, "cost_delta")
}

fn cache(state: &str) -> Result<()> {
    ensure(read("env")?.lines().last() == Some(state), "cost_refs")
}

fn cost(rows: &mut Vec<Value>) -> Result<()> {
    let z = std::env::var_os("ZYME").ok_or("cost_binary")?;
    let base = std::env::current_dir()?;
    ensure(
        std::env::var_os("GITHUB_ENV").as_deref() == Some(base.join("env").as_os_str())
            && std::env::var_os("GITHUB_STEP_SUMMARY").as_deref()
                == Some(base.join("summary").as_os_str())
            && !Path::new("env").try_exists()?
            && !Path::new("summary").try_exists()?,
        "cost_fixture",
    )?;
    fs::create_dir("target")?;
    run_step(rows, 1)?;
    run_step(rows, 2)?;
    observations(&read(ROWS)?)?;
    run_step(rows, 3)?;
    ensure(!Path::new(HISTORY).try_exists()?, "cost_failed_history")?;
    require_lines("summary", &["failed tests"])?;
    const MAC: &str = "aarch64-apple-darwin";
    fixture(MAC, "host", false)?;
    run_step(rows, 4)?;
    ensure(!read(HISTORY)?.is_empty(), "cost_history")?;
    fixture(MAC, "host", true)?;
    run_step(rows, 5)?;
    delta(&report()?)?;
    require_lines(
        "summary",
        &[
            "|tests|110|+10|100|+90|0|",
            "|setup_plus_run_ns|audit_after_every_credit|2000000|3000000|+1000000|",
        ],
    )?;
    fixture(MAC, "other", true)?;
    run_step(rows, 6)?;
    let mismatch = report()?;
    ensure(
        mismatch[1][0].is_null() && mismatch[2][2][2] == json!([]),
        "cost_host",
    )?;
    run_step(rows, 7)?;
    cache("ZYME_REFS=miss")?;
    for name in [
        "release",
        "oracle",
        "wtn",
        "wtn-scale",
        "wtn-mdm",
        "wtn-vpn",
    ] {
        fs::copy(&z, Path::new("target/refs").join(name))?;
    }
    run_step(rows, 8)?;
    run_step(rows, 9)?;
    cache("ZYME_REFS=hit")?;
    use std::io::Write;
    fs::OpenOptions::new()
        .append(true)
        .open("target/refs/release")?
        .write_all(b"x\n")?;
    run_step(rows, 10)?;
    cache("ZYME_REFS=miss")?;
    fixture("aarch64-unknown-linux-gnu", "other", true)?;
    run_step(rows, 11)?;
    let linux = report()?;
    ensure(
        linux[1][0].is_null() && linux[2][2][2] == json!([]),
        "cost_linux",
    )?;
    require_lines("summary", &["GNU time"])
}

pub(super) fn run(mode: &str) -> Result<Value> {
    let mut rows = vec![];
    match mode {
        "queue" | "queue-check" => return queue::read(io::stdin().lock(), mode == "queue-check"),
        "queue-main" | "queue-branch" => {
            return queue::release(io::stdin().lock(), mode == "queue-branch");
        }
        "route" => run_step(&mut rows, 0)?,
        "cost" => cost(&mut rows)?,
        _ => return Err("cost_mode".into()),
    }
    Ok(json!([13, 108, mode, rows, false]))
}
