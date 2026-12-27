use super::{Bytes, require};
use crate::{Result, Value, json};
use std::io::{Read, Write};
use std::process::{Command, Stdio};

pub(super) const REPO: &str = "kimjooyoon/wtn-zyme";
pub(super) const BRANCHES: [&str; 2] = ["main", "native/check"];
const WORKFLOWS: [&str; 2] = [".github/workflows/0.yml", ".github/workflows/2.yml"];

fn output(cmd: &mut Command, input: &[u8], max: usize) -> Result<Vec<u8>> {
    let mut child = cmd
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()?;
    let mut buf = Vec::new();
    let result = (|| -> Result<()> {
        child.stdin.take().ok_or("stdin")?.write_all(input)?;
        child
            .stdout
            .take()
            .ok_or("stdout")?
            .take(max as u64 + 1)
            .read_to_end(&mut buf)?;
        require(buf.len() <= max, "wire_limit")
    })();
    if result.is_err() {
        let _ = child.kill();
    }
    let status = child.wait()?;
    result?;
    require(status.success(), "transport")?;
    Ok(buf)
}

fn git() -> Command {
    let mut cmd = Command::new("git");
    cmd.arg("--no-replace-objects")
        .env("GIT_TERMINAL_PROMPT", "0");
    cmd
}

pub(super) fn refs() -> Result<[String; 2]> {
    let raw = output(
        git().args([
            "ls-remote",
            "--refs",
            "https://github.com/kimjooyoon/wtn-zyme.git",
            "refs/heads/main",
            "refs/heads/native/check",
        ]),
        b"",
        512,
    )?;
    let mut refs = [String::new(), String::new()];
    for line in std::str::from_utf8(&raw)?.lines() {
        let (sha, branch) = line.split_once("\trefs/heads/").ok_or("ref")?;
        let i = BRANCHES.iter().position(|s| *s == branch).ok_or("branch")?;
        require(
            refs[i].is_empty() && sha.len() == 40 && sha.bytes().all(|c| c.is_ascii_hexdigit()),
            "sha",
        )?;
        refs[i] = sha.to_owned();
    }
    require(refs.iter().all(|s| !s.is_empty()), "missing_branch")?;
    Ok(refs)
}

pub(super) fn ancestry(refs: &[String; 2]) -> Result<()> {
    require(
        git()
            .args(["merge-base", "--is-ancestor", &refs[0], &refs[1]])
            .stderr(Stdio::null())
            .status()?
            .success(),
        "ancestry",
    )
}

pub(super) fn files(sha: &str) -> Result<Bytes> {
    let mut paths = vec![
        "ci/source.json",
        "ci/bulk.json",
        "ci/vectors.jsonl",
        "ci/bundle.json",
        "ci/stream.json",
        "ci/resale.json",
        "ci/fixtures.json",
        "proof/ledger/resume.smt2",
        "proof/ledger/octets.smt2",
        "proof/ledger/recheck.smt2",
        "proof/ledger/usage.smt2",
        "proof/ledger/crash.smt2",
        "proof/ledger/spans.smt2",
        "proof/ledger/race.smt2",
        "proof/ledger/bundle.smt2",
        "proof/ledger/stream.smt2",
        "proof/ledger/Resale.smt2",
        "ci/ledger-pairs.sh",
        crate::native::duel::REVIEW_PROOF.0,
        crate::native::duel::GATHER_PROOF.0,
        crate::native::duel::FLIGHT_PROOF.0,
    ];
    paths.extend(crate::native::duel::proof_files().map(|(key, _)| key));
    let request = paths
        .iter()
        .map(|p| format!("{sha}:{p}\n"))
        .collect::<String>();
    let raw = output(
        git().args(["cat-file", "--batch"]),
        request.as_bytes(),
        4 << 20,
    )?;
    let mut rest = raw.as_slice();
    let mut result = Bytes::new();
    for path in paths {
        let nl = rest.iter().position(|&c| c == b'\n').ok_or("git_record")?;
        let header = std::str::from_utf8(&rest[..nl])?;
        rest = &rest[nl + 1..];
        if (matches!(path, "ci/fixtures.json" | "ci/ledger-pairs.sh")
            || path == crate::native::duel::REVIEW_PROOF.0
            || path == crate::native::duel::GATHER_PROOF.0
            || path == crate::native::duel::FLIGHT_PROOF.0
            || crate::native::duel::proof_files().any(|(k, _)| k == path))
            && header == format!("{sha}:{path} missing")
        {
            continue;
        }
        let (_, size) = header.split_once(" blob ").ok_or("blob")?;
        let n = size.parse::<usize>()?;
        require(rest.get(n) == Some(&b'\n'), "length")?;
        result.insert(path.to_string(), rest[..n].to_vec());
        rest = &rest[n + 1..];
    }
    require(rest.is_empty(), "trailing")?;
    Ok(result)
}

pub(super) fn api(path: &str, max: usize) -> Result<Vec<u8>> {
    output(
        Command::new("gh")
            .args(["api", &format!("repos/{REPO}/actions/{path}")])
            .env("GH_HOST", "github.com")
            .env("GH_PROMPT_DISABLED", "1")
            .env("GH_NO_UPDATE_NOTIFIER", "1")
            .env_remove("GH_HTTP_UNIX_SOCKET")
            .env_remove("GH_DEBUG"),
        b"",
        max,
    )
}
pub(super) fn json_api(path: &str) -> Result<Value> {
    Ok(serde_json::from_slice(&api(path, 2 << 20)?)?)
}

pub(super) fn number(v: &Value) -> Result<u64> {
    v.as_u64()
        .filter(|n| (1..=9_007_199_254_740_991).contains(n))
        .ok_or("positive_id".into())
}

#[derive(Clone, Debug)]
pub(super) struct Run {
    pub(super) lane: usize,
    pub(super) sha: String,
    pub(super) id: u64,
    pub(super) attempt: u64,
    pub(super) repo: u64,
    pub(super) state: String,
}

impl Run {
    pub(super) fn source(&self) -> Value {
        json!([self.sha, self.id, self.attempt])
    }
    fn matches(row: &Value, lane: usize, sha: &str) -> bool {
        row["event"] == "push"
            && row["head_branch"] == BRANCHES[lane]
            && row["path"] == WORKFLOWS[lane]
            && row["head_sha"] == sha
    }

    fn parse(row: &Value, lane: usize, sha: &str) -> Result<Self> {
        require(
            Self::matches(row, lane, sha)
                && row["repository"]["full_name"] == REPO
                && row["head_repository"]["full_name"] == REPO
                && row["head_repository"]["id"] == row["repository"]["id"],
            "origin",
        )?;
        let state = match row["status"].as_str() {
            Some("completed") => row["conclusion"]
                .as_str()
                .filter(|s| {
                    matches!(
                        *s,
                        "success"
                            | "failure"
                            | "cancelled"
                            | "timed_out"
                            | "skipped"
                            | "action_required"
                            | "neutral"
                            | "stale"
                            | "startup_failure"
                    )
                })
                .ok_or("conclusion")?,
            Some(s @ ("queued" | "in_progress" | "waiting" | "requested" | "pending"))
                if row["conclusion"].is_null() =>
            {
                s
            }
            _ => return Err("status".into()),
        };
        Ok(Self {
            lane,
            sha: sha.to_owned(),
            id: number(&row["id"])?,
            attempt: number(&row["run_attempt"])?,
            repo: number(&row["repository"]["id"])?,
            state: state.to_owned(),
        })
    }

    pub(super) fn pick(v: &Value, lane: usize, sha: &str) -> Result<Self> {
        let rows = v["workflow_runs"].as_array().ok_or("workflow_runs")?;
        require(v["total_count"] == rows.len(), "incomplete")?;
        let mut matching = rows.iter().filter(|r| Self::matches(r, lane, sha));
        let first = matching.next();
        if let Some(row) = first
            && matching.next().is_none()
        {
            return Self::parse(row, lane, sha);
        }
        let state = if first.is_none() {
            "missing"
        } else {
            "ambiguous"
        };
        Ok(Self {
            lane,
            sha: sha.into(),
            id: 0,
            attempt: 0,
            repo: 0,
            state: state.into(),
        })
    }

    pub(super) fn current(lane: usize, sha: &str) -> Result<Self> {
        Self::pick(
            &json_api(&format!("runs?event=push&head_sha={sha}&per_page=100"))?,
            lane,
            sha,
        )
    }

    pub(super) fn exact(lane: usize, sha: &str, id: u64) -> Result<Self> {
        let run = Self::parse(&json_api(&format!("runs/{id}"))?, lane, sha)?;
        require(run.id == id, "run_id")?;
        Ok(run)
    }
}

pub(super) fn status(runs: &[Run; 2]) -> Result<Value> {
    let [a, b] = runs;
    require(
        a.sha != b.sha && (a.id == 0 || b.id == 0 || (a.id != b.id && a.repo == b.repo)),
        "identity",
    )?;
    let mut next = json!(["wtn-zyme-source", 12, a.id, b.id]);
    let mut hold = Vec::new();
    let mut rows = Vec::new();
    for r in runs {
        let branch = BRANCHES[r.lane];
        rows.push(json!([
            branch,
            r.sha,
            (r.id != 0).then_some(r.id),
            (r.attempt != 0).then_some(r.attempt),
            r.state
        ]));
        if r.state != "success" {
            if matches!(
                r.state.as_str(),
                "queued" | "in_progress" | "waiting" | "requested" | "pending" | "missing"
            ) {
                if hold.is_empty() {
                    next = json!(["wait"]);
                }
            } else {
                next = json!(["inspect", branch]);
            }
            hold.push(json!([branch, r.state]));
        }
    }
    Ok(
        json!({"v":1,"runs":rows,"hold":hold,"eligible":false,"dispatch":false,"authority":[],"next":next}),
    )
}
