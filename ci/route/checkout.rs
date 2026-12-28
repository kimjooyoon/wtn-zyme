use super::{capture, segment, span};
use serde_json::json;
use std::{
    env, fs, io,
    path::Path,
    process::{Command, ExitCode, Stdio},
    time::{Duration, Instant},
};

const PEERS: &[u8] = include_bytes!("../peers.json");
const GRAPH: &[u8] = include_bytes!("../source.json");
const SOURCES: [&str; 4] = ["wtn", "needs", "deals", "lines"];
const BUDGET: Duration = Duration::from_secs(30);
type Pin<'a> = [&'a str; 3];

fn pins(raw: &[u8]) -> Option<Vec<Pin<'_>>> {
    let rows: Vec<Pin<'_>> = serde_json::from_slice(raw).ok()?;
    if !(1..=32).contains(&rows.len()) {
        return None;
    }
    for (i, &[slug, repo, sha]) in rows.iter().enumerate() {
        if !segment(slug)
            || !segment(repo)
            || !span::revision(sha)
            || rows[..i].iter().any(|r| r[0] == slug)
        {
            return None;
        }
    }
    Some(rows)
}

fn native(raw: &[u8], stores: bool) -> Option<Vec<Pin<'_>>> {
    let all = pins(raw)?;
    SOURCES[if stores { 2 } else { 0 }..]
        .iter()
        .map(|name| {
            all.iter()
                .copied()
                .find(|row| row[0] == *name && row[1] == *name)
        })
        .collect()
}

fn graph(stage: &Path) -> Option<Vec<Pin<'static>>> {
    let rows = pins(GRAPH)?;
    let list = fs::read_to_string(stage.join("pins")).ok()?;
    let expected = rows
        .iter()
        .map(|[slug, repo, sha]| format!("{slug}\t{repo}\t{sha}\n"))
        .collect::<String>();
    (list == expected).then_some(rows)
}

fn git(dir: &Path) -> Command {
    let mut cmd = Command::new("git");
    cmd.current_dir(dir)
        .env("LC_ALL", "C")
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("GIT_NO_REPLACE_OBJECTS", "1")
        .env_remove("GH_TOKEN")
        .env_remove("GITHUB_TOKEN")
        .stdin(Stdio::null());
    cmd
}

fn exact(output: &[u8], rev: &str) -> bool {
    output.strip_suffix(b"\n") == Some(rev.as_bytes())
}

fn at(dir: &Path, name: &str, rev: &str) -> bool {
    git(dir)
        .args(["rev-parse", "--verify", name])
        .output()
        .is_ok_and(|o| o.status.success() && exact(&o.stdout, rev))
}

fn run(dir: &Path, args: &[&str]) -> bool {
    git(dir).args(args).status().is_ok_and(|s| s.success())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Fetch {
    Ready,
    Network,
    Deadline,
    Rejected,
}

fn transient(bytes: &[u8]) -> bool {
    let Ok(line) = std::str::from_utf8(bytes) else {
        return false;
    };
    let Some((url, message)) = line.trim_end().split_once("': ") else {
        return false;
    };
    url.starts_with("fatal: unable to access 'https://github.com/kimjooyoon/")
        && !line.trim_end().contains(['\r', '\n'])
        && [
            "Failed to connect to github.com port 443",
            "Could not resolve host: github.com",
            "Recv failure: Connection reset by peer",
            "Connection timed out",
            "Operation timed out",
            "The requested URL returned error: 502",
            "The requested URL returned error: 503",
            "The requested URL returned error: 504",
        ]
        .iter()
        .any(|s| message.starts_with(s))
}

fn attempt(cmd: &mut Command, limit: Duration) -> Fetch {
    match capture(cmd, limit, true) {
        Ok((s, _)) if s.success() => Fetch::Ready,
        Ok((s, b)) if s.code() == Some(128) && transient(&b) => Fetch::Network,
        Err(e) if e.kind() == io::ErrorKind::TimedOut => Fetch::Deadline,
        _ => Fetch::Rejected,
    }
}

fn fetch(
    [slug, _, rev]: Pin<'_>,
    mut request: impl FnMut() -> Fetch,
    backoff: impl FnOnce(),
) -> bool {
    let start = Instant::now();
    let first = request();
    if first == Fetch::Ready {
        return true;
    }
    let second = if matches!(first, Fetch::Network | Fetch::Deadline) {
        backoff();
        Some(request())
    } else {
        None
    };
    let label = |r| match r {
        Fetch::Ready => "ready",
        Fetch::Network => "transport",
        Fetch::Deadline => "timeout",
        Fetch::Rejected => "refused",
    };
    eprintln!(
        "{}",
        json!([
            "zyme.fetch.1",
            slug,
            rev,
            label(first),
            second.map(label),
            start.elapsed().as_millis()
        ])
    );
    second == Some(Fetch::Ready)
}

fn fresh(dir: &Path, mut read: impl FnMut(&Path) -> Fetch) -> Fetch {
    let temp = dir.join(".incoming");
    if fs::create_dir(&temp).is_err() || !run(&temp, &["init", "-q"]) {
        return Fetch::Rejected;
    }
    let result = read(&temp);
    if result == Fetch::Ready && fs::rename(temp.join(".git"), dir.join(".git")).is_err() {
        return Fetch::Rejected;
    }
    if fs::remove_dir_all(temp).is_err() {
        return Fetch::Rejected;
    }
    result
}

fn acquire(dir: &Path, pin @ [_, repo, rev]: Pin<'_>, graph: bool) -> bool {
    let url = format!("https://github.com/kimjooyoon/{repo}.git");
    materialize(dir, pin, graph, |stage| {
        let mut cmd = git(stage);
        cmd.args(["fetch", "-q", "--no-tags", "--depth=1", &url, rev]);
        attempt(&mut cmd, BUDGET)
    })
}

fn materialize(
    dir: &Path,
    pin @ [_, _, rev]: Pin<'_>,
    graph: bool,
    mut read: impl FnMut(&Path) -> Fetch,
) -> bool {
    if fs::create_dir(dir).is_err() {
        return false;
    }
    if !fetch(
        pin,
        || {
            fresh(dir, |stage| match read(stage) {
                Fetch::Ready if !at(stage, "FETCH_HEAD^{commit}", rev) => Fetch::Rejected,
                other => other,
            })
        },
        || std::thread::sleep(Duration::from_secs(1)),
    ) {
        return false;
    }
    let ok = if graph {
        run(dir, &["update-ref", "HEAD", rev])
    } else {
        run(dir, &["checkout", "--detach", "-q", rev])
    };
    ok && at(dir, "HEAD", rev)
}

fn batch(mode: &str, root: &Path, rows: &[Pin<'_>]) -> bool {
    let verify = mode == "verify";
    if !verify && rows.iter().any(|r| !matches!(root.join(r[0]).symlink_metadata(), Err(e) if e.kind()==io::ErrorKind::NotFound)) {
        return false;
    }
    std::thread::scope(|s| {
        let threads = rows
            .iter()
            .map(|&pin| {
                s.spawn(move || {
                    let dir = root.join(pin[0]);
                    if verify {
                        at(&dir, "HEAD", pin[2]) && run(&dir, &["diff", "--quiet", "HEAD", "--"])
                    } else {
                        acquire(&dir, pin, mode == "graph")
                    }
                })
            })
            .collect::<Vec<_>>();
        threads.into_iter().all(|j| j.join().unwrap_or(false))
    })
}

pub(super) fn entry() -> ExitCode {
    let args = env::args_os().skip(1).collect::<Vec<_>>();
    let (mode, root, rows) = match args.as_slice() {
        [cmd] if matches!(cmd.to_str(), Some("sources" | "stores" | "verify")) => (
            cmd.to_str().unwrap(),
            Path::new(".."),
            native(PEERS, cmd == "stores"),
        ),
        [cmd, path] if cmd == "graph" => ("graph", Path::new(path), graph(Path::new(path))),
        _ => return ExitCode::from(2),
    };
    if rows.is_some_and(|r| batch(mode, root, &r)) {
        ExitCode::SUCCESS
    } else {
        eprintln!("{}", json!(["zyme.checkout.1", mode, false]));
        ExitCode::FAILURE
    }
}

#[cfg(test)]
#[path = "checkout_tests.rs"]
mod tests;
