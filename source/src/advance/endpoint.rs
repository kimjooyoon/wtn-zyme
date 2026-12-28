use super::require;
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
