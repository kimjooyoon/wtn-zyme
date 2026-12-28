use crate::{Result, Value, gate::read, hash, json, record::record};
use sha2::{Digest, Sha256};
use std::{
    env, fs,
    io::{Read, Write},
    path::Path,
    process::Command,
    time::{SystemTime, UNIX_EPOCH},
};
mod artifacts;
mod proof;
#[cfg(test)]
mod tests;

fn check(ok: bool, tag: &'static str) -> Result<()> {
    if !ok {
        return Err(tag.into());
    }
    Ok(())
}

fn select(before: &Value, after: &Value) -> Result<Value> {
    wtn_zyme::Agent::open(None)
        .and_then(|mut a| a.request(&json!([55, 9, before, after])))
        .map_err(|_| "claim_scope".into())
}

fn now() -> Result<u64> {
    Ok(SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs())
}

fn identity() -> Result<Value> {
    let head = Command::new("git")
        .args(["--no-replace-objects", "rev-parse", "HEAD"])
        .output()?;
    let id = String::from_utf8(head.stdout)?;
    let sha = id.trim();
    let host = match (env::consts::ARCH, env::consts::OS) {
        ("aarch64", "macos") => "arm64_apple",
        ("aarch64", "linux") => "arm64_linux",
        _ => return Err("claim_host".into()),
    };
    check(
        head.status.success()
            && env::var("GITHUB_SHA")? == sha
            && env::var("GITHUB_ACTIONS")? == "true"
            && env::var("GITHUB_REPOSITORY")? == "kimjooyoon/wtn-zyme"
            && env::var("RUSTFLAGS")? == "-Ctarget-cpu=native"
            && env::var("CARGO_INCREMENTAL")? == "0",
        "claim_head",
    )?;
    let mut tools = Vec::new();
    for (tool, flag) in [("rustc", "-vV"), ("cargo", "-V"), ("cc", "--version")] {
        let info = Command::new(tool).arg(flag).output()?;
        check(info.status.success(), "claim_tool")?;
        tools.push(hash(&info.stdout));
    }
    let scope = json!([
        env::var("GITHUB_JOB")?,
        host,
        tools,
        hash(include_bytes!("../../../bridge/Cargo.lock")),
        hash(include_bytes!("../../../bridge/claim/Cargo.lock")),
        hash(include_bytes!("../../../ci/supply.json"))
    ]);
    Ok(json!([
        sha,
        env::var("GITHUB_RUN_ID")?.parse::<u64>()?,
        env::var("GITHUB_RUN_ATTEMPT")?.parse::<u64>()?,
        host,
        hash(&serde_json::to_vec(&scope)?)
    ]))
}

fn manifest(root: &Path, src: &str) -> Result<String> {
    let pattern = "wtn-zyme = { path = \"..\" }";
    let path = root.to_str().ok_or("build_root")?;
    check(
        root.is_absolute()
            && path
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || b" /_-.+".contains(&c))
            && src.lines().filter(|&r| r == pattern).count() == 1,
        "claim_manifest",
    )?;
    Ok(src.replacen(pattern, &format!("wtn-zyme = {{ path = \"{path}\" }}"), 1))
}

fn root() -> Result<()> {
    identity()?;
    let dir = env::current_dir()?;
    let changes = Command::new("git")
        .args([
            "--no-replace-objects",
            "status",
            "--porcelain=v1",
            "--untracked-files=no",
            "--ignore-submodules=none",
        ])
        .output()?;
    check(
        changes.status.success() && changes.stdout.is_empty(),
        "claim_checkout",
    )?;
    let template = include_str!("../../../bridge/Cargo.toml");
    check(
        fs::read("bridge/Cargo.toml")? == template.as_bytes(),
        "claim_recipe",
    )?;
    print!("{}", manifest(&dir, template)?);
    Ok(())
}

fn digest(file: &Path, root: &Path, slot: usize) -> Result<String> {
    use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
    let path = file.canonicalize()?;
    let relative = path
        .strip_prefix(root)
        .map_err(|_| "claim_outside_target")?;
    let dirs = relative.parent().ok_or("claim_parent")?;
    let layout: Vec<u8> = dirs
        .iter()
        .take(9)
        .map(|d| match d.to_str() {
            Some("release") => 1,
            Some("deps") => 2,
            Some("build") => 3,
            Some("debug") => 4,
            _ => 0,
        })
        .collect();
    let meta = file.symlink_metadata()?;
    eprintln!(
        "{}",
        json!([13, 92, "layout", slot, layout, meta.is_file()])
    );
    check(
        (1..=8).contains(&layout.len())
            && layout.contains(&1)
            && !layout.contains(&4)
            && (slot < 3 || layout == [1]),
        "claim_profile_path",
    )?;
    check(
        meta.is_file() && file.file_name() == path.file_name(),
        "claim_file",
    )?;
    let mut fd = fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW)
        .open(&path)?;
    let actual = fd.metadata()?;
    check(
        actual.is_file() && actual.dev() == meta.dev() && actual.ino() == meta.ino(),
        "claim_changed",
    )?;
    let len = actual.len();
    check((1..=(128 << 20)).contains(&len), "claim_size")?;
    let mut sum = Sha256::new();
    let mut block = [0u8; 32768];
    let mut bytes = 0;
    loop {
        let n = fd.read(&mut block)?;
        if n == 0 {
            break;
        }
        bytes += n as u64;
        check(bytes <= len, "claim_bytes")?;
        sum.update(&block[..n]);
    }
    check(bytes == len, "claim_bytes")?;
    Ok(hex::encode(sum.finalize()))
}

pub(crate) fn verify(data: &Value) -> Result<()> {
    let [p, at, plan, c, out, usage, proof] = data.as_array().ok_or("claim_record")?.as_slice()
    else {
        return Err("claim_fields".into());
    };
    let [key, tag, status, ms, rss] = usage.as_array().ok_or("claim_cost")?.as_slice() else {
        return Err("claim_measures".into());
    };
    check(
        *key == 7
            && *tag == "claim.compile"
            && *status == 0
            && ms.is_u64()
            && rss.as_u64().is_some_and(|v| v > 0),
        "claim_usage",
    )?;
    check(
        at.as_array().is_some_and(|a| a.len() == 2)
            && plan == &select(p, at)?
            && c.as_array().is_some_and(|a| a.len() == 8)
            && c[0] == at[0]
            && c[1].as_u64() >= at[1].as_u64()
            && out == &select(p, c)?
            && (out[5] != true || plan[3] == 0)
            && *proof == proof::verify(false)?,
        "claim_replay",
    )
}

fn prepare(before: Value, host: Value, clock: u64) -> Result<Value> {
    let at = json!([host, clock]);
    let plan = select(&before, &at)?;
    Ok(json!([before, at, plan]))
}

pub(super) fn entry(args: &[String]) -> Result<bool> {
    let value = match args {
        [op] if op == "0" => {
            root()?;
            return Ok(true);
        }
        [op, log, target] if op == "1" => artifacts::capture(log, target, 0)?,
        [op, file] if op == "2" => prepare(record(&read(file, 4096)?)?, identity()?, now()?)?,
        [op, file, ticket] if op == "3" => {
            let before = record(&read(file, 4096)?)?;
            let host = identity()?;
            let input = prepare(before, host, now()?)?;
            let mut output = fs::File::create_new(ticket)?;
            writeln!(output, "{input}")?;
            output.flush()?;
            json!(u8::from(input[2][3] == 0))
        }
        [op, file, log, target, time] if op == "4" => {
            let input = record(&read(file, 8192)?)?;
            let [before, at, plan] = input.as_array().ok_or("claim_in")?.as_slice() else {
                return Err("claim_in".into());
            };
            let c = artifacts::capture(log, target, 1)?;
            let out = select(before, &c)?;
            let data = json!([
                before,
                at,
                plan,
                c,
                out,
                record(&read(time, 1024)?)?,
                proof::verify(true)?
            ]);
            verify(&data)?;
            eprintln!(
                "{}",
                json!([
                    13, 92, "observed", data[4][5], data[4][3], data[3][5], data[3][6], data[5]
                ])
            );
            data
        }
        [op, file] if op == "5" => {
            let input = record(&read(file, 16384)?)?;
            verify(&input)?;
            json!([input[2], input[4], input[5]])
        }
        _ => return Err("claim_args".into()),
    };
    println!("{value}");
    Ok(true)
}
