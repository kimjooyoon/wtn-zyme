use super::{KERNEL, Path, PathBuf, Result, Value, digest, edits, env, fs, json};
use wtn_zyme::blood_live::{Capture, capture};

mod pair;
pub(super) use pair::units::run as units;
mod runner;
#[cfg(test)]
mod tests;

fn load(file: &str) -> Result<Value> {
    Ok(serde_json::from_slice(&fs::read(file)?)?)
}

fn path(stage: &Path, item: Capture) -> PathBuf {
    stage.join(Path::new(item.source).file_name().unwrap())
}

fn scope(key: &str) -> Result<Capture> {
    capture(key)
        .filter(|item| item.scope == key)
        .ok_or("capture_scope".into())
}

fn number(s: &str, limit: u64) -> bool {
    s.bytes().all(|c| c.is_ascii_digit()) && s.parse::<u64>().is_ok_and(|v| v <= limit)
}

fn valid(id: &str, args: &[String]) -> bool {
    match (id, args) {
        (_, []) => true,
        ("rewardread", [mask, gross]) => number(mask, 511) && number(gross, u64::MAX),
        ("rewardread", _) => false,
        (_, [s]) if s.is_empty() => true,
        ("rewardresume" | "rewardflow", [s]) => number(s, 14),
        ("choice", [s]) => s.len() == 1 && number(s, 8),
        ("approval", [s]) => s.len() == 1 && number(s, 1),
        (k, [s]) => {
            s.len() <= 2
                && (s.len() == 1 || !s.starts_with('0'))
                && number(
                    s,
                    match k {
                        "rewardrevision" => 4,
                        "targetascii" => 58,
                        "targethistory" => 47,
                        _ => return false,
                    },
                )
        }
        _ => false,
    }
}

fn declarations(text: &str) -> Vec<&str> {
    text.lines()
        .filter_map(|s| s.strip_prefix("theorem ")?.split_ascii_whitespace().next())
        .collect()
}

fn references(text: &str) -> Vec<&str> {
    text.split("\x60\x60")
        .skip(1)
        .map(|s| {
            let n = s
                .bytes()
                .take_while(|c| c.is_ascii_alphanumeric() || *c == b'_')
                .count();
            &s[..n]
        })
        .collect()
}

fn names(item: Capture, spec: &Value, live: &str) -> Result<Value> {
    if pair::applies(item.scope) {
        return pair::names(item, spec, live);
    }
    let kernel = &spec["kernel"];
    let mut all = Vec::new();
    for unit in item.units {
        let file = Path::new(item.source).with_file_name(format!("{unit}.lean"));
        let text = fs::read_to_string(file)?;
        let list = declarations(&text);
        if list.is_empty() || kernel["theorems"][*unit] != json!(list) {
            return Err("unit_theorems".into());
        }
        all.extend(list.into_iter().map(str::to_owned));
    }
    let list = declarations(live);
    if kernel["verifier"] != "blood-lean"
        || references(&fs::read_to_string(item.audit)?) != all
        || list.is_empty()
        || kernel["live"]["theorems"] != json!(list)
        || references(live) != list
    {
        return Err("witness_theorems".into());
    }
    let count = match item.scope {
        "rewardflow" => Some("witnesses"),
        "rewardrevision" => Some("pairs"),
        "rewardresume" => Some("processes"),
        _ => None,
    };
    if count.is_some_and(|k| spec["rust"][k] != list.len()) {
        return Err("witness_count".into());
    }
    if matches!(item.scope, "targetascii" | "targethistory")
        && spec["rust"]["cases"] != live.lines().filter(|line| line.starts_with("  ⟨")).count()
    {
        return Err("witness_cases".into());
    }
    Ok(json!({"theorems":all.len(),"live":list.len()}))
}

fn portfolio(report: &Value, scopes: &[&str]) -> Result<()> {
    let rows = report["rows"].as_array().ok_or("portfolio_rows")?;
    let pins = wtn_zyme::blood_scopes().collect::<Vec<_>>();
    if report["v"] != 1
        || report["engine"] != "blood-lean"
        || report["kernel"] != KERNEL
        || report["status"] != "verified"
        || report["compiled"] != wtn_zyme::blood_sources().count()
        || report["table"] != digest(Path::new("src/blood/table.rs"))?
        || rows.len() != pins.len()
    {
        return Err("portfolio".into());
    }
    for (row, (key, roots, index)) in rows.iter().zip(pins) {
        if row[0] != key || row[2] != roots || row[4] != index {
            return Err("portfolio_scope".into());
        }
    }
    if scopes.iter().any(|s| !rows.iter().any(|r| r[0] == *s)) {
        return Err("portfolio_missing".into());
    }
    Ok(())
}

pub(super) fn coverage(key: &str) -> Result<Value> {
    let report = load("target/evidence/blood.json")?;
    let (scope, roots, pin) = wtn_zyme::blood_scopes()
        .find(|(k, _, _)| *k == key)
        .ok_or("unknown_scope")?;
    portfolio(&report, &[scope])?;
    edits::unchanged(&[scope])?;
    Ok(
        json!({"v":1,"scope":scope,"roots":roots,"index_sha256":pin,"table":report["table"],
        "engine":"blood-lean","binding":"portfolio","matched":true,"authority":[]}),
    )
}

fn matches_source(item: Capture, live: &str) -> Result<()> {
    if fs::read(item.source)? != live.as_bytes() {
        return Err(format!("capture_changed:{}", item.scope).into());
    }
    Ok(())
}

fn bind(
    item: Capture,
    stage: &Path,
    spec: &Value,
    report: &mut Value,
    emit: Option<&Path>,
) -> Result<()> {
    let mut rows = Vec::new();
    let mut scopes = Vec::new();
    for c in std::iter::once(item).chain(item.requires.map(scope).transpose()?) {
        let trace = path(stage, c);
        let text = fs::read_to_string(&trace)?;
        let checks = names(c, &load(c.spec)?, &text)?;
        if c == item {
            report["kernel"] = checks;
            if item.scope == "targetascii" {
                let n = spec["bounds"].as_array().ok_or("bounds")?.len();
                if report["budget"] != spec["budget"]
                    || report["budget"].as_array().is_none_or(|a| a.len() != n)
                    || text.lines().filter(|l| l.starts_with(" ⟨")).count() != n
                {
                    return Err("budget".into());
                }
            }
        }
        if emit.is_none() {
            matches_source(c, &text)?;
        }
        scopes.push(c.scope);
        rows.push(json!([c.source, digest(&trace)?]));
    }
    if let Some(dir) = emit {
        fs::create_dir(dir)?;
        for key in &scopes {
            let c = scope(key)?;
            fs::copy(path(stage, c), path(dir, c))?;
        }
        *report =
            json!({"v":1,"status":"candidate","sources":rows,"verified":false,"authority":[]});
        return Ok(());
    }
    edits::unchanged(&scopes)?;
    if env::var("GITHUB_ACTIONS").as_deref() == Ok("true") {
        let mut proof = "catalog";
        if matches!(env::var("GITHUB_JOB").as_deref(), Ok("z1" | "l1")) {
            portfolio(&load("target/evidence/blood.json")?, &scopes)?;
            proof = "portfolio";
        }
        let receipt = json!({"v":1,"scope":item.scope,"engine":"blood-lean","kernel":KERNEL,
            "binding":proof,"sources":rows,"table":digest(Path::new("src/blood/table.rs"))?,
            "matched":true,"authority":[]});
        fs::create_dir_all("target/evidence")?;
        fs::write(
            format!("target/evidence/live-{}.json", item.scope),
            serde_json::to_vec(&receipt)?,
        )?;
    }
    Ok(())
}

pub(super) fn run(key: &str, argv: &[String]) -> Result<Value> {
    let item = scope(key)?;
    let (trace, args, out) = match argv {
        [mode, dir] if mode == "emit" && !dir.is_empty() && !Path::new(dir).try_exists()? => {
            (true, &[][..], Some(Path::new(dir)))
        }
        [] => (pair::applies(key), &[][..], None),
        [level, ..] if level.is_empty() && pair::applies(key) => return Err("capture_input".into()),
        [level, rest @ ..] if matches!(level.as_str(), "" | "0" | "1") && valid(key, rest) => {
            (level == "1", rest, None)
        }
        _ => return Err("capture_input".into()),
    };
    let stage = PathBuf::from(env::var_os("ZYME_LIVE_STAGE").ok_or("stage")?);
    if !stage.is_absolute() || fs::read_dir(&stage)?.next().is_some() {
        return Err("capture_stage".into());
    }
    let spec = load(item.spec)?;
    let mut report = if pair::applies(key) {
        pair::run(item, &spec, &stage, trace, args)?
    } else {
        runner::run(item, &spec, &stage, trace, args)?
    };
    if trace {
        bind(item, &stage, &spec, &mut report, out)?;
    }
    Ok(report)
}
