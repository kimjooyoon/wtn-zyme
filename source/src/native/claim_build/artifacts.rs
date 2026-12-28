use super::*;
use std::path::PathBuf;

fn lib(row: &Value, dir: &Path, i: usize, role: u64) -> Result<String> {
    let id = row["package_id"].as_str().ok_or("build_package")?;
    let src = Path::new(row["manifest_path"].as_str().ok_or("build_manifest")?);
    let package = ["wtn-zyme", "deals", "lines"][i];
    let name = ["wtn_zyme", "deals", "lines"][i];
    let mode = if i == 0 {
        check(
            id.starts_with("path+file://")
                && src.canonicalize()? == Path::new("Cargo.toml").canonicalize()?,
            "compiler_origin",
        )?;
        "compiler"
    } else if role == 0 {
        check(
            id.starts_with("path+file://") && src.ends_with(format!("{package}/Cargo.toml")),
            "bridge_origin",
        )?;
        "path"
    } else {
        check(
            id.starts_with(&format!("git+https://github.com/kimjooyoon/{package}#")),
            "claim_origin",
        )?;
        "locked_git"
    };
    let names = row["filenames"].as_array().ok_or("claim_filenames")?;
    let mut paths = names
        .iter()
        .filter_map(Value::as_str)
        .map(PathBuf::from)
        .filter(|p| p.extension().is_some_and(|s| s == "rlib"));
    let path = paths.next().ok_or("claim_rlib")?;
    check(
        paths.next().is_none()
            && path
                .file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.starts_with(&format!("lib{name}-"))),
        "claim_rlib_name",
    )?;
    let sum = digest(&path, dir, i)?;
    Ok(hash(&serde_json::to_vec(&(mode, package, sum))?))
}

pub(super) fn capture(log: &str, dir: &str, role: u64) -> Result<Value> {
    let host = identity()?;
    let root = Path::new(dir).canonicalize()?;
    let release = root.join("release");
    check(release.canonicalize()? == release, "claim_release")?;
    let exe = if role == 0 {
        "wtn-zyme-bridge"
    } else {
        "wtn-zyme-claim"
    };
    let mut done = false;
    let (mut count, mut hits, mut mask) = (0usize, 0usize, 0u8);
    let mut output: [Option<String>; 4] = [None, None, None, None];
    for line in read(log, 4 << 20)?.split_inclusive(|b| *b == b'\n') {
        check(!done, "claim_trailing")?;
        let row = record(line)?;
        if row["reason"] == "build-finished" {
            done = row["success"] == true;
            check(done, "claim_failed")?;
            continue;
        }
        if row["reason"] != "compiler-artifact" {
            continue;
        }
        let fresh = row["fresh"].as_bool().ok_or("claim_fresh")?;
        hits += usize::from(fresh);
        count += 1;
        let target = &row["target"];
        let Some(i) = ["wtn_zyme", "deals", "lines", exe]
            .iter()
            .position(|n| target["name"] == *n)
        else {
            continue;
        };
        let profile = &row["profile"];
        check(
            output[i].is_none()
                && profile["opt_level"] == "3"
                && profile["overflow_checks"] == true
                && profile["test"] == false
                && profile["debug_assertions"] == false,
            "claim_profile",
        )?;
        let sum = if i < 3 {
            check(target["kind"] == json!(["lib"]), "claim_lib")?;
            mask |= u8::from(fresh) << i;
            lib(&row, &root, i, role)?
        } else {
            let path = Path::new(row["executable"].as_str().ok_or("claim_exe")?);
            check(
                target["kind"] == json!(["bin"]) && path.canonicalize()? == release.join(exe),
                "claim_bin",
            )?;
            digest(path, &root, i)?
        };
        output[i] = Some(sum);
    }
    let [Some(a), Some(b), Some(c), Some(bin)] = output else {
        return Err("claim_missing".into());
    };
    check(done, "claim_end")?;
    let result = json!([host, now()?, role, [a, b, c], mask, count, hits, bin]);
    if role == 0 {
        select(&result, &json!([result[0], result[1]]))?;
    }
    Ok(result)
}
