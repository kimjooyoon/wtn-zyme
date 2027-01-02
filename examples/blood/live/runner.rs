use super::*;
use std::collections::BTreeMap;
use std::process::{Command, Stdio};

type Bins = BTreeMap<String, PathBuf>;

fn build(dir: &Path, target: &Path, bins: &[&str], profile: Option<&str>) -> Result<Bins> {
    let mut cargo = Command::new("cargo");
    cargo
        .args([
            "build",
            "--quiet",
            "--locked",
            "--offline",
            "--message-format=json-render-diagnostics",
            "--manifest-path",
        ])
        .arg(dir.join("Cargo.toml"))
        .arg("--target-dir")
        .arg(target);
    if let Some(p) = profile {
        cargo.args(["--profile", p]);
    }
    for bin in bins {
        cargo.args(["--bin", bin]);
    }
    let result = cargo
        .stdin(Stdio::null())
        .stderr(Stdio::inherit())
        .output()?;
    if !result.status.success() {
        return Err("runner_build".into());
    }
    let mut found = Bins::new();
    let mut ok = false;
    for row in serde_json::Deserializer::from_slice(&result.stdout).into_iter::<Value>() {
        let row = row?;
        if row["reason"] == "build-finished" {
            ok = row["success"] == true;
        }
        if row["reason"] == "compiler-artifact"
            && let (Some(name), Some(path)) =
                (row["target"]["name"].as_str(), row["executable"].as_str())
            && bins.contains(&name)
        {
            let path = fs::canonicalize(path)?;
            if !path.is_file() || found.insert(name.into(), path).is_some() {
                return Err("runner_artifact".into());
            }
        }
    }
    if !ok || found.len() != bins.len() {
        return Err("runner_missing".into());
    }
    Ok(found)
}

fn previous(stage: &Path, target: &Path, source: &Value, key: &str) -> Result<PathBuf> {
    let rev = source[key]
        .as_str()
        .filter(|s| s.len() == 40 && s.bytes().all(|c| matches!(c,b'0'..=b'9'|b'a'..=b'f')))
        .ok_or("revision")?;
    let (repo, id, bin, profile) = match key {
        "wtn" => (
            env::var_os("WTN_ROOT").unwrap_or_else(|| "../wtn".into()),
            "rewardread",
            "wtn",
            Some("agent"),
        ),
        "prior" => (".".into(), "legacy", "wtn-zyme", None),
        _ => return Err("source".into()),
    };
    let dir = stage.join(key);
    let archive = dir.with_extension("tar");
    fs::create_dir(&dir)?;
    crate::run(
        Command::new("git")
            .arg("-C")
            .arg(repo)
            .args([
                "--no-optional-locks",
                "--no-replace-objects",
                "archive",
                "--format=tar",
                "--output",
            ])
            .arg(&archive)
            .arg(rev),
        "archive",
    )?;
    crate::run(
        Command::new("tar")
            .arg("-xf")
            .arg(archive)
            .arg("-C")
            .arg(&dir),
        "extract",
    )?;
    let target = target.join(format!("proof-{id}-{rev}"));
    Ok(build(&dir, &target, &[bin], profile)?
        .remove(bin)
        .ok_or("binary")?)
}

fn execute(cmd: &mut Command, spec: &Value) -> Result<Value> {
    let out = cmd.stdin(Stdio::null()).stderr(Stdio::inherit()).output()?;
    if !out.status.success() {
        return Err("runner".into());
    }
    let report: Value = serde_json::from_slice(&out.stdout)?;
    if !spec["rust"].is_object() || report["rust"] != spec["rust"] {
        return Err("runtime_scope".into());
    }
    Ok(report)
}

fn reward(target: &Path, bins: &[&str]) -> Result<Bins> {
    build(Path::new("ci/rewards"), target, bins, None)
}

fn read(target: &Path, stage: &Path, trace: bool, args: &[String]) -> Result<Value> {
    let item = capture("rewardread").ok_or("read")?;
    let bins = reward(target, &["reward-read"])?;
    let mut cmd = Command::new(&bins["reward-read"]);
    cmd.args(args).env_remove("READ_CASES");
    if trace {
        cmd.env("READ_CASES", path(stage, item));
    }
    execute(&mut cmd, &load(item.spec)?)
}

pub(super) fn run(
    item: Capture,
    spec: &Value,
    stage: &Path,
    trace: bool,
    args: &[String],
) -> Result<Value> {
    let target = PathBuf::from(env::var_os("CARGO_TARGET_DIR").unwrap_or_else(|| "target".into()));
    let case = args.first().map_or("", String::as_str);
    let level = if trace { "1" } else { "0" };
    match item.scope {
        "rewardread" => read(&target, stage, trace, args),
        "targethistory" | "targetascii" => {
            let history = item.scope == "targethistory";
            let (bin, key) = if history {
                ("target-history", "HISTORY_TRACE")
            } else {
                ("target-ascii", "TARGET_TRACE")
            };
            let prior = previous(stage, &target, &spec["source"], "prior")?;
            let current = build(Path::new("."), &target, &["wtn-zyme"], None)?;
            let bins = build(
                Path::new("proof/induction/rewardrestart"),
                &target,
                &[bin],
                None,
            )?;
            let mut cmd = Command::new(&bins[bin]);
            cmd.arg(case)
                .env("TMPDIR", stage)
                .env("Z_PRIOR", prior)
                .env("Z_CURRENT", &current["wtn-zyme"])
                .env_remove(key);
            if history {
                cmd.env(
                    "READ_HISTORY",
                    previous(stage, &target, &spec["source"], "wtn")?,
                );
            }
            if trace {
                cmd.env(key, path(stage, item));
            }
            let report = execute(&mut cmd, spec)?;
            if history && trace {
                read(&target, stage, true, &[])?;
            }
            Ok(report)
        }
        scope => {
            let bins: &[&str] = match scope {
                "rewardflow" => &["reward-capture"],
                "rewardresume" => &["reward-capture", "reward-resume"],
                "rewardrevision" => &["reward-capture", "reward-resume", "reward-revision"],
                _ => return Err("runner_scope".into()),
            };
            let main = *bins.last().ok_or("runner_name")?;
            let bins = reward(&target, bins)?;
            let mut cmd = Command::new(&bins[main]);
            cmd.args([case, level])
                .env(
                    "FLOW_CASES",
                    path(stage, capture("rewardflow").ok_or("flow")?),
                )
                .env("FLOW_CAPTURE", &bins["reward-capture"]);
            if scope == "rewardrevision" {
                let host = build(Path::new("bridge"), &target, &["wtn-zyme-bridge"], None)?;
                cmd.env("REVISION_CASES", path(stage, item))
                    .env("RESUME_WORKER", &bins["reward-resume"])
                    .env("MATCH_ROOT", stage)
                    .env("MATCH_HOST", &host["wtn-zyme-bridge"]);
            } else if scope == "rewardresume" {
                cmd.env("RESTART_CASES", path(stage, item));
            }
            execute(&mut cmd, spec)
        }
    }
}
