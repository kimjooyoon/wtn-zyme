mod checkout;
mod clock;
#[cfg(test)]
mod decision_tests;
mod history;
#[cfg(test)]
mod history_tests;
mod jobs;
#[cfg(test)]
mod jobs_tests;

use serde_json::{Value, json};
use sha2::{Digest, Sha256};
type Bytes = std::collections::BTreeMap<String, Vec<u8>>;
type Result<T, E = Box<dyn std::error::Error>> = std::result::Result<T, E>;
fn hash(b: &[u8]) -> String {
    hex::encode(Sha256::digest(b))
}
fn require(ok: bool, field: &'static str) -> Result<()> {
    if ok { Ok(()) } else { Err(field.into()) }
}
#[path = "../../source/src/advance/archive.rs"]
mod archive;
mod original;
mod push;
#[path = "../../source/src/advance/endpoint.rs"]
mod remote;
#[path = "../../src/actions/span.rs"]
mod span;
use std::{
    env,
    fs::OpenOptions,
    io::{self, Read, Write},
    process::{Command, ExitCode, Stdio},
    time::{SystemTime, UNIX_EPOCH},
};

#[path = "../../src/actions/lane.rs"]
mod lane;
mod placement;
use lane::{LINUX, limit as policy_number};
const MAC: &str = "macos-15";
const MAX: u64 = 4 << 20;
type Decision = (Option<String>, String, String);

fn choose(host: &str, reason: &str) -> Decision {
    (None, host.to_owned(), reason.to_owned())
}

fn decide(
    branch: &str,
    (own, attempt): (u64, u64),
    mut now: impl FnMut() -> u64,
    history: &Value,
    mut get: impl FnMut(u64) -> Option<Value>,
) -> Decision {
    let at = now();
    let Some((pin, ids)) = history::select(history, branch, own, at) else {
        return choose(LINUX, "history_invalid");
    };
    let Some(observations) = history::observations(history, branch, own, at, &ids) else {
        return (pin, LINUX.into(), "history_invalid".into());
    };
    let mut available = policy_number("take") as usize;
    if branch == "native/check"
        && let Some(sha) = pin.as_deref()
        && let Some(main) = placement::recent(history, sha, own, at)
        && let Some(id) = main["id"].as_u64()
    {
        available = available.saturating_sub(1);
        if let Some(jobs) = get(id)
            && let Some(note) = placement::matched(main, sha, own, now(), &jobs)
        {
            println!("{note}");
            return (pin, LINUX.into(), format!("verified_main.{id}"));
        }
    }
    if attempt > 1 && available > 0 {
        available -= 1;
        let previous = attempt - 1;
        if let Some(page) = get(own)
            && let Some((job, seconds)) = jobs::missed(&page, own, previous, now())
        {
            println!(
                "{}",
                json!([
                    "zyme.route.1",
                    own,
                    own,
                    job,
                    "capacity",
                    seconds,
                    "s",
                    policy_number("queue_s")
                ])
            );
            return (pin, LINUX.into(), format!("capacity.{own}.{previous}"));
        }
    }
    for history::Observation { id, pressure_only } in observations.into_iter().take(available) {
        let Some(payload) = get(id) else {
            return (pin, LINUX.into(), "jobs_unavailable".into());
        };
        if branch == "native/arm64"
            && let Some(note) = placement::paired(history, own, now(), id, &payload)
        {
            println!("{note}");
            return (None, LINUX.into(), format!("paired_check.{id}"));
        }
        let Some((reason, observed)) = jobs::observe(&payload, now()) else {
            return (pin, LINUX.into(), "jobs_invalid".into());
        };
        if let Some((job, seconds)) = observed {
            println!(
                "{}",
                serde_json::json!([
                    "zyme.route.1",
                    own,
                    id,
                    job,
                    reason,
                    seconds,
                    "s",
                    policy_number("queue_s")
                ])
            );
        }
        match reason {
            "empty" => continue,
            "acquired" if pressure_only => continue,
            "acquired" => return (pin, MAC.into(), format!("acquired.{id}")),
            "queue" | "capacity" => {
                return (pin, LINUX.into(), format!("{reason}.{id}"));
            }
            _ => return (pin, LINUX.into(), "jobs_invalid".into()),
        }
    }
    (pin, MAC.into(), "preferred".into())
}

fn api(path: &str) -> Option<Value> {
    let mut cmd = Command::new("gh");
    cmd.args(["api", path])
        .env("GH_PROMPT_DISABLED", "1")
        .env("GH_NO_UPDATE_NOTIFIER", "1");
    response(&mut cmd, std::time::Duration::from_secs(8))
}

fn response(cmd: &mut Command, limit: std::time::Duration) -> Option<Value> {
    let (status, bytes) = capture(cmd, limit, false).ok()?;
    status
        .success()
        .then(|| serde_json::from_slice(&bytes).ok())?
}

fn capture(
    cmd: &mut Command,
    limit: std::time::Duration,
    errors: bool,
) -> io::Result<(std::process::ExitStatus, Vec<u8>)> {
    use std::os::unix::process::CommandExt;
    use std::time::{Duration, Instant};
    let start = Instant::now();
    let mut child = cmd
        .process_group(0)
        .stdin(Stdio::null())
        .stdout(if errors {
            Stdio::null()
        } else {
            Stdio::piped()
        })
        .stderr(if errors {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .spawn()?;
    let pipe: Box<dyn Read + Send> = if errors {
        Box::new(child.stderr.take().unwrap())
    } else {
        Box::new(child.stdout.take().unwrap())
    };
    let (tx, rx) = std::sync::mpsc::sync_channel(1);
    std::thread::spawn(move || {
        let mut bytes = Vec::new();
        let output = pipe.take(MAX + 1).read_to_end(&mut bytes).and_then(|n| {
            if n as u64 <= MAX {
                Ok(bytes)
            } else {
                Err(io::ErrorKind::InvalidData.into())
            }
        });
        let _ = tx.send(output);
    });
    let result = (|| {
        let bytes = rx
            .recv_timeout(limit.saturating_sub(start.elapsed()))
            .map_err(|e| match e {
                std::sync::mpsc::RecvTimeoutError::Timeout => io::ErrorKind::TimedOut,
                _ => io::ErrorKind::BrokenPipe,
            })??;
        while start.elapsed() < limit {
            if let Some(status) = child.try_wait()? {
                return Ok((status, bytes));
            }
            std::thread::sleep(Duration::from_millis(2));
        }
        Err(io::ErrorKind::TimedOut.into())
    })();
    if result.is_err() {
        let _ = Command::new("/bin/kill")
            .args(["-KILL", &format!("-{}", child.id())])
            .stderr(Stdio::null())
            .status();
        let _ = child.kill();
        let _ = child.wait();
    }
    result
}

#[test]
fn slow_child_fails_closed_before_the_host_job_timeout() {
    use std::time::{Duration, Instant};
    let now = Instant::now();
    assert!(
        response(
            Command::new("/bin/sleep").arg("5"),
            Duration::from_millis(40)
        )
        .is_none()
    );
    assert!(now.elapsed() < Duration::from_secs(4));
}

fn segment(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 100
        && s != "."
        && s != ".."
        && s.bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"_.-".contains(&c))
}

fn paired_push(branch: &str, event: &str, history: &Value, own: u64, at: u64) -> Option<Decision> {
    if branch != lane::PAIRED || event != "push" {
        return None;
    }
    let pin = history::select(history, branch, own, at).and_then(|v| v.0);
    Some((pin, LINUX.to_owned(), "paired_push".to_owned()))
}

fn auto() -> Option<Decision> {
    let repo = env::var("GITHUB_REPOSITORY").ok()?;
    let (owner, name) = repo.split_once('/')?;
    if !segment(owner) || !segment(name) {
        return None;
    }
    let reference = env::var("GITHUB_REF").ok()?;
    let branch = reference
        .strip_prefix("refs/heads/")
        .filter(|b| matches!(*b, lane::PAIRED | "native/arm64"))
        .unwrap_or("main");
    let tail = "runs?event=push&per_page=30";
    let own = env::var("GITHUB_RUN_ID")
        .ok()?
        .parse::<u64>()
        .ok()
        .filter(|x| *x > 0)?;
    let base = format!("repos/{repo}/actions");
    let history = api(&format!("{base}/{tail}"))?;
    let now = || {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs()
    };
    let event = env::var("GITHUB_EVENT_NAME").unwrap_or_default();
    if let Some(pair) = paired_push(branch, &event, &history, own, now()) {
        return Some(pair);
    }
    let attempt = env::var("GITHUB_RUN_ATTEMPT")
        .ok()
        .and_then(|s| s.parse::<u64>().ok())
        .unwrap_or(1);
    Some(decide(branch, (own, attempt), now, &history, |id| {
        if id == own && attempt > 1 {
            api(&format!(
                "{base}/runs/{id}/attempts/{}/jobs?per_page=30",
                attempt - 1
            ))
        } else {
            api(&format!("{base}/runs/{id}/jobs?per_page=30"))
        }
    }))
}

fn policy(s: &str, f: impl FnOnce() -> Option<Decision>) -> Option<Decision> {
    match s {
        MAC | LINUX => Some(choose(s, "explicit")),
        "" | "auto" => Some(f().unwrap_or_else(|| choose(LINUX, "history_unavailable"))),
        _ => None,
    }
}

fn emit((verified, host, reason): Decision) -> io::Result<()> {
    let output = env::var_os("GITHUB_OUTPUT").ok_or(io::ErrorKind::InvalidInput)?;
    let mut w = OpenOptions::new().create(true).append(true).open(output)?;
    if let Some(v) = verified {
        writeln!(w, "verified={v}")?;
    }
    if let Some(ticket) = original::read() {
        writeln!(w, "original={ticket}")?;
    }
    writeln!(w, "host={host}\nreason={reason}")
}

fn main() -> ExitCode {
    if env::args_os().len() > 1 {
        return checkout::entry();
    }
    let choice = env::var("ZYME_HOST").unwrap_or_default();
    let Some(answer) = policy(&choice, auto) else {
        return ExitCode::from(2);
    };
    match emit(answer) {
        Ok(()) => ExitCode::SUCCESS,
        Err(_) => ExitCode::FAILURE,
    }
}

#[test]
fn explicit_hosts_skip_all_remote_work_and_invalid_repositories_are_rejected() {
    for host in [LINUX, MAC] {
        assert_eq!(policy(host, || panic!()), Some(choose(host, "explicit")));
    }
    assert_eq!(policy("unknown", || panic!()), None);
    assert_eq!(
        policy("auto", || None),
        Some(choose(LINUX, "history_unavailable"))
    );
    for s in ["..", ".", "a/b", "", "\n", "x?y"] {
        assert!(!segment(s));
    }
}

#[test]
fn decision_uses_the_registered_limits() {
    assert_eq!(
        [
            policy_number("queue_s"),
            policy_number("window_s"),
            policy_number("take")
        ],
        [120, 3600, 6]
    );
}
