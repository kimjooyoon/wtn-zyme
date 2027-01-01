use super::{Path, Result, Value, check, hash, json, pipe};
use crate::record::{digest, record};
use std::{
    env,
    fs::{self, OpenOptions},
    io::{Read, Write},
    os::unix::fs::{DirBuilderExt, OpenOptionsExt},
    process::Command,
    time::{SystemTime, UNIX_EPOCH},
};
use wtn_zyme::Agent;
mod proof;
#[cfg(test)]
mod tests;
pub(crate) const FILE: &str = "wtn-zyme/source/src/native/duel/original.rs";
pub(super) use proof::MODEL;
const FILES: [&str; 2] = ["wtn", "wtn-trial"];
const LIMIT: u64 = 32 << 20;
type Pair = [Vec<u8>; 2];

fn now() -> Result<u64> {
    Ok(SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs())
}
fn read(file: &Path, limit: u64) -> Result<Vec<u8>> {
    let f = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(file)?;
    let m = f.metadata()?;
    check(
        m.is_file() && (1..=limit).contains(&m.len()),
        "original_file",
    )?;
    let mut buf = Vec::with_capacity(m.len() as usize + 1);
    f.take(m.len() + 1).read_to_end(&mut buf)?;
    check(buf.len() as u64 == m.len(), "original_bytes")?;
    Ok(buf)
}
fn files(dir: &Path) -> Result<Pair> {
    check(dir.symlink_metadata()?.is_dir(), "original_dir")?;
    Ok([
        read(&dir.join(FILES[0]), LIMIT)?,
        read(&dir.join(FILES[1]), LIMIT)?,
    ])
}
fn checks(pair: &Pair) -> Value {
    json!([hash(&pair[0]), hash(&pair[1])])
}

fn write(dir: &Path, pair: &Pair, private: bool) -> Result<()> {
    if private || !dir.try_exists()? {
        fs::DirBuilder::new().mode(0o700).create(dir)?;
    }
    check(dir.symlink_metadata()?.is_dir(), "original_dir")?;
    for (name, data) in FILES.into_iter().zip(pair) {
        let path = dir.join(name);
        let stage = dir.join(format!(".{name}-{}", std::process::id()));
        let mut f = OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(if private { 0o500 } else { 0o600 })
            .open(&stage)?;
        f.write_all(data)?;
        drop(f);
        fs::rename(stage, path)?;
    }
    Ok(())
}

fn platform() -> Result<&'static str> {
    match (std::env::consts::ARCH, std::env::consts::OS) {
        ("aarch64", "macos") => Ok("arm64_apple"),
        ("aarch64", "linux") => Ok("arm64_linux"),
        _ => Err("original_platform".into()),
    }
}

fn scope(base: &Path) -> Result<(Value, Value)> {
    let pin = record(include_bytes!("../../../../ci/source.json"))?;
    let wtn = pin
        .as_array()
        .and_then(|arr| arr.iter().find(|p| p[0] == "wtn" && p[1] == "wtn"))
        .ok_or("original_pin")?;
    let version = |tool: &str, args: &[&str]| -> Result<String> {
        let blob = pipe::exchange(Command::new(tool).args(args), b"", 32768, "original_host")?;
        check(!blob.is_empty(), "original_tool")?;
        Ok(hash(&blob))
    };
    let host = platform()?;
    let model = if host == "arm64_apple" {
        version("sysctl", &["-n", "machdep.cpu.brand_string"])?
    } else {
        let cpu = fs::read_to_string("/proc/cpuinfo")?;
        let set: std::collections::BTreeSet<_> = cpu
            .lines()
            .filter(|s| s.starts_with("CPU ") || s.starts_with("Features"))
            .collect();
        check(!set.is_empty(), "original_cpu")?;
        hash(&serde_json::to_vec(&set)?)
    };
    let parts = json!([
        model,
        version("rustc", &["-vV"])?,
        version("rustc", &["--print", "cfg", "-Ctarget-cpu=native"])?,
        version("cargo", &["-V"])?,
        version("cc", &["--version"])?,
        version("uname", &["-r"])?,
        env::var("RUSTFLAGS").ok(),
    ]);
    let identity = hash(&serde_json::to_vec(&parts)?);
    let recipe = hash(&serde_json::to_vec(&(
        hash(include_bytes!("../../../../ci/ledger-reference.sh")),
        hash(include_bytes!("../../../../ci/ledger-pairs.sh")),
        hash(include_bytes!("../../../../ci/review.sh")),
        hash(include_bytes!("../../../../bridge/sparse.toml")),
        hash(include_bytes!("../../advance/image.rs")),
        hash(include_bytes!("../../advance/image/inputs.rs")),
        hash(include_bytes!("original.rs")),
        hash(include_bytes!("../../../../ci/route/push.rs")),
        hash(include_bytes!("../../../../src/actions/span.rs")),
        hash(include_bytes!("../../../../src/actions/original.rs")),
    ))?);
    Ok((
        json!([
            wtn[2],
            hash(&read(&base.join("wtn/Cargo.lock"), 2 << 20)?),
            identity,
            recipe,
            host
        ]),
        parts,
    ))
}

fn enabled() -> bool {
    let var = |name| env::var(name).unwrap_or_default();
    var("GITHUB_ACTIONS") == "true"
        && var("GITHUB_EVENT_NAME") == "push"
        && var("GITHUB_REPOSITORY") == "kimjooyoon/wtn-zyme"
        && matches!(
            var("GITHUB_REF").as_str(),
            "refs/heads/main" | "refs/heads/native/check"
        )
        && var("RUSTFLAGS") == "-Ctarget-cpu=native"
        && var("CARGO_INCREMENTAL") == "0"
        && var("CARGO_PROFILE_RELEASE_STRIP") == "symbols"
        && var("CARGO_PROFILE_RELEASE_INCREMENTAL") == "false"
        && [
            "CARGO_BUILD_TARGET",
            "CARGO_ENCODED_RUSTFLAGS",
            "RUSTC_WRAPPER",
            "RUSTC_WORKSPACE_WRAPPER",
        ]
        .iter()
        .all(|k| var(k).is_empty())
}

fn prior() -> Option<Value> {
    let input = env::var("ZYME_ORIGINAL").ok()?;
    if input.len() > 1024 {
        return None;
    }
    let proof = serde_json::from_str::<Value>(&input).ok()?;
    let base = env::var("ZYME_BEFORE").ok()?;
    let head = env::var("GITHUB_SHA").ok()?;
    let span = crate::push::capture(Path::new("."), &base, &head)?;
    (proof[0][0] == span[1][2]).then_some(proof)
}

fn select(scope: &Value, obs: &Value) -> Result<Value> {
    Agent::open(None)
        .and_then(|mut a| a.request(&json!([55, 7, scope, obs])))
        .map_err(|_| "original_policy".into())
}

fn offer(scope: &Value, prior: Value, at: u64, cache: &Path, stage: &Path) -> Result<Value> {
    check(!stage.try_exists()?, "original_stage")?;
    let mut obs = json!([prior, at, null]);
    let mut rule = select(scope, &obs)?;
    if rule[3] == 5
        && let Ok(data) = files(cache)
    {
        let digests = checks(&data);
        if digests[0] != digests[1] {
            obs[2] = digests;
            rule = select(scope, &obs)?;
            if rule[3] == 0 {
                write(stage, &data, true)?;
            }
        }
    }
    Ok(json!([scope, obs, rule]))
}

pub(in crate::native) fn entry(mode: &str, base: &str, target: &str) -> Result<Value> {
    let base = Path::new(base);
    let target = Path::new(target);
    check(
        base.is_absolute()
            && target.is_absolute()
            && base.symlink_metadata()?.is_dir()
            && target.symlink_metadata()?.is_dir(),
        "original_root",
    )?;
    let stage = base.join("verified");
    let cache = target.join("zyme-scip");
    let (identity, parts) = scope(base)?;
    if mode == "0" {
        let receipt = if enabled() { prior() } else { None };
        return offer(
            &identity,
            receipt.unwrap_or_default(),
            now()?,
            &cache,
            &stage,
        );
    }
    if mode == "2" {
        let r = record(&read(&base.join("reference"), 16384)?)?;
        check(
            r[0] == "original" && r[1][0] == identity && parts[6] == "-Ctarget-cpu=native",
            "review_host",
        )?;
        let image = read(&target.join("release/examples/review-cost"), LIMIT)?;
        let root = base.join("wtn-zyme");
        let trace = crate::advance::image::inputs::capture(&root)?;
        let object = read(
            &root.join("bridge/review.o"),
            crate::advance::image::OBJECT_LIMIT,
        )?;
        let origin = json!([
            env::var("GITHUB_SHA")?,
            env::var("GITHUB_RUN_ID")?.parse::<u64>()?,
            env::var("GITHUB_RUN_ATTEMPT")?.parse::<u64>()?
        ]);
        return crate::advance::image::capture_build(
            &image,
            &object,
            &identity[3],
            &parts,
            &origin,
            &trace,
        );
    }
    check(mode == "1", "original_args")?;
    let offer = record(&read(&base.join("offer"), 4096)?)?;
    check(
        offer[0] == identity && select(&offer[0], &offer[1])? == offer[2],
        "original_offer",
    )?;
    let reused = offer[2][3] == 0;
    let bytes = if reused {
        check(
            enabled() && prior().as_ref() == Some(&offer[1][0]),
            "original_host",
        )?;
        files(&stage)?
    } else {
        let data = files(&target.join("release"))?;
        write(&stage, &data, true)?;
        data
    };
    let pair = checks(&bytes);
    let issued = now()?;
    check(
        pair[0] != pair[1] && (!reused || pair == offer[1][2]),
        "original_output",
    )?;
    let saved = enabled() && write(&cache, &bytes, false).is_ok();
    let proof = proof::run(&identity, true)?;
    Ok(json!(["original", offer, issued, pair, saved, proof]))
}

pub(super) fn present(build: &Value) -> bool {
    build
        .as_array()
        .and_then(|a| a.last())
        .is_some_and(|v| v[0] == "original")
}

pub(super) fn verify(
    value: &Value,
    pin: &Value,
    wt: &Value,
    platform: &str,
    run: u64,
) -> Result<Value> {
    let [tag, offer, issued, pair, saved, proof] =
        value.as_array().ok_or("original_raw")?.as_slice()
    else {
        return Err("original_raw".into());
    };
    let [scope, obs, rule] = offer.as_array().ok_or("original_offer")?.as_slice() else {
        return Err("original_offer".into());
    };
    let at = issued.as_u64().ok_or("original_clock")?;
    check(
        tag == "original"
            && scope[0] == *pin
            && scope[4] == platform
            && select(scope, obs)? == *rule
            && (obs[1].as_u64().ok_or("original_seen")?..(1 << 53)).contains(&at)
            && saved.is_boolean()
            && pair
                .as_array()
                .is_some_and(|arr| arr.len() == 2 && arr.iter().all(digest))
            && pair[0] != pair[1]
            && pair[0] == *wt
            && *proof == proof::run(scope, false)?,
        "original_binding",
    )?;
    if !obs[0].is_null() {
        check(
            obs[0][0][1].as_u64().is_some_and(|n| n < run),
            "original_parent_run",
        )?;
    }
    let reused = rule[3] == 0;
    check(
        !reused || (obs[2] == *pair && at - obs[0][4].as_u64().ok_or("original_stamp")? < 3600),
        "original_match",
    )?;
    Ok(
        json!(["scale","original",{"key":rule[2],"pin":pin,"issued_s":issued,"binaries":pair,
        "observed":obs[1],"prior":obs[0],"used":reused,"compiled":if reused{0}else{2},"stored":saved,
        "reason":rule[3],"proof":proof,"measurement_reuse":false,"retest":true,"dispatch":false}]),
    )
}

pub(super) fn bind(row: &mut Value, binding: &Value) -> Result<()> {
    let Some(seal) = binding.get("push") else {
        return Ok(());
    };
    let prior = &row[2]["prior"];
    check(
        prior.is_null()
            || (!seal.is_null() && seal[2] == prior[0][0] && seal[3] == binding["pins"][3][1]),
        "original_range",
    )?;
    row[2]["push"] = seal.clone();
    Ok(())
}
