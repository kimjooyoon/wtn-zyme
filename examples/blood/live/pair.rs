use super::*;
use std::process::{Command, Stdio};
mod inputs;
mod outputs;
mod proof;
pub(super) mod units;

pub(super) fn applies(key: &str) -> bool {
    matches!(key, "choice" | "approval")
}

fn host(target: &Path, spec: &Value) -> Result<PathBuf> {
    let explicit = env::var_os("ZYME").filter(|name| !name.is_empty());
    let mut selected = explicit.map(PathBuf::from);
    if selected.is_none() {
        let sources = spec["host"]["fresh"].as_array();
        for mode in ["release", "debug"] {
            let file = PathBuf::from(format!("target/{mode}/wtn-zyme"));
            if mode == "debug" && sources.is_none() {
                break;
            }
            if !file.is_file() {
                continue;
            }
            let time = file.metadata()?.modified()?;
            if sources.is_none_or(|xs| {
                xs.iter().all(|v| {
                    v.as_str()
                        .and_then(|path| fs::metadata(path).ok()?.modified().ok())
                        .is_some_and(|t| t < time)
                })
            }) {
                selected = Some(file);
                break;
            }
        }
    }
    let exe = if let Some(file) = selected {
        file
    } else {
        crate::run(
            Command::new("cargo")
                .args([
                    "build",
                    "--quiet",
                    "--offline",
                    "--locked",
                    "--bin",
                    "wtn-zyme",
                    "--target-dir",
                ])
                .arg(target),
            "host_build",
        )?;
        target.join("debug/wtn-zyme")
    };
    let exe = exe.canonicalize()?;
    if !exe.is_file() {
        return Err("host_type".into());
    }
    let kind = Command::new("file").arg("-Lb").arg(&exe).output()?;
    let text = std::str::from_utf8(&kind.stdout)?;
    if !kind.status.success() || !(text.contains("Mach-O") || text.contains("ELF")) {
        return Err("host_binary".into());
    }
    Ok(exe)
}

fn check(
    key: &str,
    spec: &Value,
    mode: usize,
    pick: Option<usize>,
    mut row: Value,
) -> Result<Value> {
    let mut expected = spec["expected"].as_object().ok_or("expected")?.clone();
    expected.extend(spec["levels"][mode].as_object().ok_or("level")?.clone());
    let data = row.as_object_mut().ok_or("result")?;
    let evidence = data.remove("evidence").ok_or("evidence")?;
    let mut summary = if key == "choice" {
        let fixed = load("proof/induction/choice/observed.json")?;
        let rows = data.remove("rows").ok_or("rows")?;
        if rows != fixed["rows"]
            || data.remove("sources").ok_or("sources")? != fixed["sources"]
            || data.remove("digest").ok_or("digest")? != fixed["digest"]
            || data.remove("program").ok_or("program")? != spec["program"]
            || rows
                .as_array()
                .is_none_or(|xs| xs.len() != 9 || xs.iter().enumerate().any(|(i, x)| x[0] != i))
            || rows[8][4][0] != 13
            || rows[8][7] != 12
            || &evidence != pick.map_or(&Value::Null, |i| &rows[i])
        {
            return Err("selection_rows".into());
        }
        let mut value = Value::Object(data.clone());
        value["program"] = spec["program"].clone();
        value["digest"] = fixed["digest"].clone();
        value
    } else {
        let faults = data
            .get_mut("synthetic")
            .and_then(Value::as_object_mut)
            .and_then(|m| m.remove("faults"))
            .ok_or("faults")?;
        let cases = data.get("cases").and_then(Value::as_array).ok_or("cases")?;
        if faults != spec["synthetic_faults"]
            || data.get("selected") != Some(&json!([3, 5]))
            || cases.len() != 2
            || cases.iter().zip([[0, 1, 13], [1, 0, 12]]).any(|(c, want)| {
                c.as_array().and_then(|a| a.get(..3)) != Some(&want.map(Value::from))
            })
            || &evidence != pick.map_or(&Value::Null, |i| cases.get(i).unwrap_or(&Value::Null))
        {
            return Err("approval_rows".into());
        }
        let mutations = data
            .get("faults")
            .and_then(Value::as_array)
            .ok_or("mutations")?
            .iter()
            .try_fold(0u64, |sum, x| sum.checked_add(x[0].as_u64()?))
            .ok_or("count")?;
        let view = |k: &str| data.get(k).ok_or("approval_field");
        json!({"paired":view("paired")?,"selected":view("selected")?,"digest":view("digest")?,"wtn":view("wtn")?,"opening":view("opening")?,
            "mutations":mutations,"effects":view("synthetic")?["effects"],"rejected":faults.as_array().ok_or("synthetic_faults")?.len(),"traces":view("synthetic")?["traces"]})
    };
    if data != &expected {
        return Err("control_report".into());
    }
    summary["evidence"] = evidence;
    summary["ok"] = json!(true);
    summary["kernel"] = Value::Null;
    Ok(summary)
}

pub(super) fn run(
    item: Capture,
    spec: &Value,
    stage: &Path,
    trace: bool,
    args: &[String],
) -> Result<Value> {
    let target = PathBuf::from(env::var_os("CARGO_TARGET_DIR").unwrap_or_else(|| "target".into()));
    let exe = host(&target, spec)?;
    inputs::prepare(stage, item.scope)?;
    crate::run(
        Command::new("sh")
            .arg("ci/proof-build.sh")
            .arg(stage)
            .arg(&target)
            .arg(item.scope),
        "pair_build",
    )?;
    let case = args.first().map_or("", String::as_str);
    let level = usize::from(trace);
    let mut cmd = Command::new(target.join(format!("debug/zyme-{}", item.scope)));
    cmd.args([&level.to_string(), case])
        .env("ZYME", exe)
        .env("TMPDIR", stage)
        .env_remove("CHOICE_TRACE");
    if trace {
        cmd.env("CHOICE_TRACE", path(stage, item));
    }
    let result = cmd.stdin(Stdio::null()).stderr(Stdio::inherit()).output()?;
    if !result.status.success() {
        return Err("pair_run".into());
    }
    let report = serde_json::from_slice(&result.stdout)?;
    check(
        item.scope,
        spec,
        level,
        if case.is_empty() {
            None
        } else {
            Some(case.parse()?)
        },
        report,
    )
}

pub(super) use proof::names;
