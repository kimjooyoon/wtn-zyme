use crate::{R, daemon::IssueLock};
use serde_json::{Value, json};
use std::{
    fs::{self, File},
    io::Read,
    os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt},
    path::PathBuf,
    process::{Command, Stdio},
    sync::Mutex,
    time::{Duration, Instant},
};

const API: &str = "https://api.github.com/repos/kimjooyoon/wtn-zyme/issues";
const PAGE: u64 = 25;

type Page = (u64, Instant, Vec<(u32, String)>);
pub(super) struct Work {
    pub(super) root: Option<PathBuf>,
    recent: Mutex<Option<Page>>,
    fetch: fn(&str) -> R<Value>,
}

const MAX_RESPONSE: usize = 2 << 20;

fn get(command: &mut Command, limit: Duration) -> R<Value> {
    let mut child = command
        .current_dir("/")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|_| (11, 1))?;
    let stdout = child.stdout.take().unwrap();
    let (send, recv) = std::sync::mpsc::sync_channel(1);
    let reader = std::thread::Builder::new()
        .stack_size(128 * 1024)
        .spawn(move || {
            let mut data = Vec::new();
            let size = stdout.take(MAX_RESPONSE as u64 + 1).read_to_end(&mut data);
            let _ = send.send((size, data));
        });
    let result = if let Ok(reader) = reader {
        match recv.recv_timeout(limit) {
            Ok((Ok(n), data)) if n <= MAX_RESPONSE => {
                let _ = reader.join();
                let start = Instant::now();
                loop {
                    match child.try_wait() {
                        Ok(Some(status)) if status.success() => {
                            return serde_json::from_slice(&data).map_err(|_| (11, 2));
                        }
                        Ok(None) if start.elapsed() < Duration::from_millis(500) => {
                            std::thread::sleep(Duration::from_millis(2))
                        }
                        _ => break Err((11, 1)),
                    }
                }
            }
            _ => Err((11, 1)),
        }
    } else {
        Err((11, 1))
    };
    let _ = child.kill();
    let _ = child.wait();
    result
}

fn download(url: &str) -> R<Value> {
    let path = url
        .strip_prefix("https://api.github.com/")
        .filter(|_| url.starts_with(API))
        .ok_or((11, 1))?;
    #[cfg(target_os = "macos")]
    let gh = "/opt/homebrew/bin/gh";
    #[cfg(target_os = "linux")]
    let gh = "/usr/bin/gh";
    if std::path::Path::new(gh).is_file() {
        let mut cmd = Command::new(gh);
        cmd.args(["api", "--hostname", "github.com", "--method", "GET", path])
            .env("GH_PROMPT_DISABLED", "1")
            .env("GH_NO_UPDATE_NOTIFIER", "1")
            .env_remove("GH_DEBUG");
        if let Ok(reply) = get(&mut cmd, Duration::from_secs(6)) {
            return Ok(reply);
        }
    }
    let mut cmd = Command::new("/usr/bin/curl");
    cmd.args([
        "-q",
        "--silent",
        "--fail",
        "--proto",
        "=https",
        "--connect-timeout",
        "3",
        "--max-time",
        "4",
        "--max-filesize",
        "2097152",
        url,
    ]);
    get(&mut cmd, Duration::from_secs(5))
}

fn eligible(v: &Value) -> Option<(u32, String)> {
    let n = u32::try_from(v.get("number")?.as_u64()?).ok()?;
    if n == 0
        || v.get("pull_request").is_some()
        || v["state"] != "open"
        || !v["assignees"].as_array()?.is_empty()
        || v["url"] != format!("{API}/{n}")
    {
        return None;
    }
    Some((
        n,
        v["title"]
            .as_str()?
            .chars()
            .filter(|c| !c.is_control())
            .take(256)
            .collect(),
    ))
}

fn number(n: &Value) -> R<u32> {
    n.as_u64()
        .and_then(|v| u32::try_from(v).ok())
        .filter(|v| *v > 0)
        .ok_or((27, 0))
}

impl Work {
    pub(super) fn local() -> Self {
        #[cfg(target_os = "macos")]
        let base = "Library/Application Support/io.github.kimjooyoon.wtn-zyme";
        #[cfg(target_os = "linux")]
        let base = ".local/state/io.github.kimjooyoon.wtn-zyme";
        let root = std::env::var_os("HOME")
            .map(PathBuf::from)
            .filter(|s| s.is_absolute())
            .map(|s| s.join(base));
        Self {
            root,
            recent: Mutex::default(),
            fetch: download,
        }
    }

    fn lock(&self, n: u32) -> R<Option<IssueLock>> {
        let dir = self.root.as_ref().ok_or((11, 0))?;
        let io = |_| (11, 0);
        fs::DirBuilder::new()
            .mode(0o700)
            .recursive(true)
            .create(dir)
            .map_err(io)?;
        let meta = fs::symlink_metadata(dir).map_err(io)?;
        if !meta.is_dir() || meta.permissions().mode() & 0o077 != 0 {
            return Err((11, 0));
        }
        let path = dir.join(format!("issue-{n}"));
        match fs::symlink_metadata(&path) {
            Ok(m) if !m.is_file() => return Err((11, 0)),
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err((11, 0)),
            _ => {}
        }
        let fd = File::options()
            .write(true)
            .create(true)
            .truncate(false)
            .mode(0o600)
            .open(path)
            .map_err(io)?;
        match fd.try_lock() {
            Ok(()) => Ok(Some(IssueLock(fd))),
            Err(std::fs::TryLockError::WouldBlock) => Ok(None),
            Err(_) => Err((11, 0)),
        }
    }

    fn page(&self, page: u64) -> R<Vec<(u32, String)>> {
        if let Some((previous, t, items)) = &*self.recent.lock().unwrap()
            && *previous == page
            && t.elapsed() < Duration::from_secs(30)
        {
            return Ok(items.clone());
        }
        let data = (self.fetch)(&format!(
            "{API}?state=open&sort=created&direction=desc&per_page={PAGE}&page={page}"
        ))?;
        let items = data
            .as_array()
            .filter(|v| v.len() <= PAGE as usize)
            .ok_or((11, 2))?
            .iter()
            .filter_map(eligible)
            .collect::<Vec<_>>();
        *self.recent.lock().unwrap() = Some((page, Instant::now(), items.clone()));
        Ok(items)
    }

    fn find(&self, args: &[Value]) -> R<Vec<Value>> {
        let (term, page) = match args {
            [] => ("", 1),
            [Value::String(q)] => (q.as_str(), 1),
            [Value::String(q), p] => (
                q.as_str(),
                p.as_u64()
                    .filter(|v| (1..=1000).contains(v))
                    .ok_or((27, 1))?,
            ),
            _ => return Err((27, 0)),
        };
        if term.len() > 128 {
            return Err((4, 0));
        }
        let q = term.to_lowercase();
        let mut output = vec![];
        for (n, title) in self.page(page)? {
            if (title.to_lowercase().contains(&q) || q == format!("#{n}"))
                && self.lock(n)?.is_some()
            {
                output.push(json!([n, title]));
            }
        }
        Ok(output)
    }

    pub(super) fn invoke(&self, agent: &super::Agent, name: &str, args: &[Value]) -> R<Vec<Value>> {
        let d = &agent.session.daemon;
        match (name, args) {
            ("queue", _) => crate::checks::queue::call(args),
            ("daemon", []) => Ok(vec![json!(agent.build_stats()), json!([d.mine()])]),
            ("issues", _) => self.find(args),
            ("claim_issue", [id]) => {
                let n = number(id)?;
                let held = d.mine();
                if held.is_some_and(|id| id != n) {
                    return Err((19, 0));
                }
                if eligible(&(self.fetch)(&format!("{API}/{n}"))?).map(|v| v.0) != Some(n) {
                    d.release(n);
                    return Err((21, 0));
                }
                if held.is_some() {
                    if !d.renew(n) {
                        return Err((19, 0));
                    }
                } else {
                    d.hold(n, self.lock(n)?.ok_or((19, 0))?)?;
                }
                Ok(vec![json!([n, 1])])
            }
            ("release_issue", [id]) => {
                let n = number(id)?;
                if !d.release(n) {
                    return Err((19, 0));
                }
                Ok(vec![json!([n, 0])])
            }
            _ => Err((27, 0)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Agent;
    fn data(url: &str) -> R<Value> {
        let open = json!({"number":37,"state":"open","title":"SAFE\nMixed한글","assignees":[],"url":format!("{API}/37")});
        if url.contains('?') {
            let mut assigned = open.clone();
            assigned["assignees"] = json!([{}]);
            let mut pulled = open.clone();
            pulled["pull_request"] = json!({});
            let mut closed = open.clone();
            closed["state"] = json!("closed");
            let mut other = open.clone();
            other["url"] = json!("elsewhere");
            return Ok(json!([open, assigned, pulled, closed, other, {}]));
        }
        if url.ends_with("/37") {
            Ok(open)
        } else {
            Err((11, 1))
        }
    }
    fn local(path: &std::path::Path) -> Agent {
        let mut a = Agent::managed().unwrap();
        let w = a.work.as_mut().unwrap();
        w.root = Some(path.to_path_buf());
        w.fetch = data;
        a
    }
    #[test]
    fn origin_transport_caps_bytes_time_and_status() {
        let limit = Duration::from_secs(5);
        assert_eq!(
            get(Command::new("/usr/bin/printf").arg("[4]"), limit).unwrap(),
            json!([4])
        );
        assert_eq!(
            get(Command::new("/usr/bin/printf").arg("{"), limit),
            Err((11, 2))
        );
        assert_eq!(
            get(&mut Command::new("/usr/bin/false"), limit),
            Err((11, 1))
        );
        assert_eq!(
            get(
                Command::new("/bin/sleep").arg("30"),
                Duration::from_millis(25)
            ),
            Err((11, 1))
        );
        assert_eq!(
            get(Command::new("/usr/bin/yes").arg("1"), limit),
            Err((11, 1))
        );
        assert_eq!(download("https://example.com"), Err((11, 1)));
    }

    #[test]
    fn exclusive_local_work_denies_foreign_release_and_renews() {
        let root = std::env::temp_dir().join(format!("zyme-work-{}", std::process::id()));
        fs::DirBuilder::new().mode(0o700).create(&root).unwrap();
        let mut a = local(&root);
        let mut b = local(&root);
        let work = a.work.as_ref().unwrap();
        let guard = work.lock(37).unwrap().unwrap();
        let duplicate = guard.0.try_clone().unwrap();
        assert!(work.lock(37).unwrap().is_none());
        drop(guard);
        assert!(work.lock(37).unwrap().is_some());
        drop(duplicate);
        let find = json!({"call":"issues","args":["mixed한"]});
        let claim = json!({"call":"claim_issue","args":[37]});
        let release = json!({"call":"release_issue","args":[37]});
        assert_eq!(a.tool(&find)["data"], json!([[37, "SAFEMixed한글"]]));
        assert_eq!(b.tool(&json!({"call":"issues","args":["#37"]}))["n"], 1);
        assert_eq!(
            Agent::open(None).unwrap().tool(&claim)["fault"],
            "dependency"
        );
        assert_eq!(
            a.tool(&json!({"call":"claim_issue","args":[37],"take":0}))["fault"],
            "shape"
        );
        assert!(
            a.tool(&json!({"call":"claim_issue","args":[37],"tokens":0}))
                .is_null()
        );
        assert_eq!(a.session.daemon.mine(), None);
        assert_eq!(
            a.tool(&json!({"call":"claim_issue","args":[38]}))["fault"],
            "io"
        );
        assert_eq!(
            a.tool(&json!({"call":"claim_issue","args":[37],"tokens":112}))["data"],
            json!([[37, 1]])
        );
        assert_eq!(a.tool(&claim)["data"], json!([[37, 1]]));
        assert_eq!(b.tool(&claim)["fault"], "busy-or-replay");
        assert_eq!(b.tool(&release)["fault"], "busy-or-replay");
        assert_eq!(a.tool(&json!({"call":"daemon"}))["data"][1][0], 37);
        assert_eq!(b.tool(&find)["n"], 0);
        assert_eq!(a.tool(&release)["data"], json!([[37, 0]]));
        assert_eq!(b.tool(&claim)["data"], json!([[37, 1]]));
        drop(b);
        assert_eq!(a.tool(&claim)["data"], json!([[37, 1]]));
        drop(a);
        fs::remove_file(root.join("issue-37")).unwrap();
        fs::remove_dir(root).unwrap();
    }
}
