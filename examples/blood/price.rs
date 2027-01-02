use super::*;
use std::io::BufRead;

fn select(rows: &[Value], name: &str) -> Result<PathBuf> {
    let mut it = rows
        .iter()
        .filter(|v| v["reason"] == "compiler-artifact" && v["target"]["name"] == name);
    let (Some(row), None) = (it.next(), it.next()) else {
        return Err("artifact_count".into());
    };
    if name == "wtn-zyme" {
        return Ok(PathBuf::from(
            row["executable"].as_str().ok_or("executable")?,
        ));
    }
    let mut paths = row["filenames"]
        .as_array()
        .ok_or("artifact")?
        .iter()
        .filter_map(Value::as_str)
        .filter(|s| s.ends_with(".rlib"));
    let (Some(p), None) = (paths.next(), paths.next()) else {
        return Err("rlib_count".into());
    };
    Ok(p.into())
}

pub(super) fn generate(base: &Path) -> Result<Value> {
    let mut rows = vec![];
    for line in io::BufReader::new(fs::File::open(base.join("build"))?).lines() {
        rows.push(serde_json::from_str::<Value>(&line?)?);
    }
    let bin = select(&rows, "wtn-zyme")?;
    let deps = bin.parent().ok_or("bin")?.join("deps");
    let mut runner = Command::new("rustc");
    runner
        .env("PRICE_TABLES", base.join("tables.rs"))
        .args(["--edition", "2024", "-Dwarnings", "-L"])
        .arg(format!("dependency={}", deps.display()));
    for name in ["serde_json", "rmp_serde"] {
        let lib = select(&rows, name)?;
        if lib.parent() != Some(deps.as_path()) {
            return Err("artifact_scope".into());
        }
        runner
            .arg("--extern")
            .arg(format!("{name}={}", lib.display()));
    }
    let path = base.join("price");
    run(
        runner
            .arg("proof/induction/price/runner.rs")
            .arg("-o")
            .arg(&path),
        "price_runner",
    )?;
    let out = base.join("bytes/LivePrice.lean");
    run(
        Command::new(path).env("ZYME", bin).env("PRICE_CASES", &out),
        "price",
    )?;
    Ok(json!({"v":1,"module":"LivePrice","sha256":digest(&out)?}))
}
