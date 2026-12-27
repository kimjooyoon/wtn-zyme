use super::{Agent, ORIGINAL, Result, Value, check, hash, json};
use crate::native::pipe;
use std::{
    fs::{self, OpenOptions},
    io::{Read, Write},
    os::unix::fs::{DirBuilderExt, OpenOptionsExt},
    path::{Path, PathBuf},
    process::Command,
    time::{SystemTime, UNIX_EPOCH},
};

mod proof;
#[cfg(test)]
mod tests;
pub(in crate::native::duel) use proof::MODEL;
pub(in crate::native::duel) const FILE: &str =
    "wtn-zyme/source/src/native/duel/columns/lookup/cache.rs";
const MAX: usize = 32 << 20;
const STATE: usize = 1024;
const HEADER: usize = 76;
const TAIL: usize = 64;
const SLOT: &str = "map.v1";

fn seconds() -> Result<u64> {
    Ok(SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs())
}

fn scope(pins: &Value) -> Result<Value> {
    let version = |bin: &str, flag: &str| -> Result<String> {
        let data = pipe::exchange(Command::new(bin).arg(flag), b"", 4096, "index_tool")?;
        check(!data.is_empty(), "index_version")?;
        Ok(hash(&data))
    };
    let platform = match (std::env::consts::ARCH, std::env::consts::OS) {
        ("aarch64", "macos") => "arm64_apple",
        ("aarch64", "linux") => "arm64_linux",
        _ => return Err("index_platform".into()),
    };
    let identity = hash(&serde_json::to_vec(&(
        version("rust-analyzer", "--version")?,
        version("rustc", "-vV")?,
        hash(include_bytes!("host.rs")),
        hash(include_bytes!("cache.rs")),
        hash(include_bytes!("../../../../../../ci/lookup.sh")),
    ))?);
    Ok(json!([
        pins[0],
        pins[1],
        hash(ORIGINAL),
        identity,
        platform
    ]))
}

fn select(scope: &Value, seen: &Value) -> Result<Value> {
    Agent::open(None)
        .and_then(|mut a| a.request(&json!([55, 6, scope, seen])))
        .map_err(|_| "index_policy".into())
}

fn read(path: &Path, max: usize) -> Result<Vec<u8>> {
    let f = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(path)?;
    let md = f.metadata()?;
    check(
        md.is_file() && md.len() > 0 && md.len() <= max as u64,
        "index_limit",
    )?;
    let mut bytes = Vec::with_capacity(md.len() as usize + 1);
    f.take(max as u64 + 1).read_to_end(&mut bytes)?;
    check(bytes.len() as u64 == md.len(), "index_change")?;
    Ok(bytes)
}

fn unpack(bytes: &[u8], now: u64) -> Option<(Value, &[u8], &[u8])> {
    let cut = bytes.len().checked_sub(TAIL)?;
    let key = std::str::from_utf8(bytes.get(..64)?).ok()?;
    let used = u64::from_le_bytes(bytes.get(64..72)?.try_into().ok()?);
    let size = u32::from_le_bytes(bytes.get(72..HEADER)?.try_into().ok()?) as usize;
    let stamp = std::str::from_utf8(bytes.get(cut..)?).ok()?;
    let seen = json!([key, used, now, stamp, hash(&bytes[..cut])]);
    if !crate::record::digest(&seen[0])
        || !crate::record::digest(&seen[3])
        || !(1..=STATE).contains(&size)
        || used >= 1 << 53
    {
        return None;
    }
    let index = bytes.get(HEADER + size..cut)?;
    if !(1..=MAX).contains(&index.len()) {
        return None;
    }
    Some((seen, &bytes[HEADER..HEADER + size], index))
}

pub(super) struct Cache {
    dir: PathBuf,
    scope: Value,
    seen: Value,
    decision: Value,
    offered: Option<String>,
}

impl Cache {
    pub(super) fn start(root: &Path, pins: &Value) -> Result<Self> {
        let dir = PathBuf::from(std::env::var_os("ZYME_INDEX").ok_or("index_path")?);
        Self::load(root, dir, scope(pins)?, seconds()?)
    }

    fn load(root: &Path, dir: PathBuf, scope: Value, now: u64) -> Result<Self> {
        if !dir.try_exists()? {
            match fs::DirBuilder::new().mode(0o700).create(&dir) {
                Ok(()) => (),
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => (),
                Err(e) => return Err(e.into()),
            }
        }
        check(dir.symlink_metadata()?.is_dir(), "index_dir")?;
        let body = read(&dir.join(SLOT), HEADER + STATE + MAX + TAIL).unwrap_or_default();
        let mut seen = Value::Null;
        let mut offered = None;
        if let Some((view, state, index)) = unpack(&body, now) {
            seen = view;
            if select(&scope, &seen)?[3] == 0 {
                let target = root.join("target");
                fs::create_dir_all(&target)?;
                check(target.symlink_metadata()?.is_dir(), "index_target")?;
                for (name, data) in [("map.scip", index), ("map.state", state)] {
                    fs::File::create_new(target.join(name))?.write_all(data)?;
                }
                offered = Some(hash(index));
            }
        }
        let decision = select(&scope, &seen)?;
        Ok(Self {
            dir,
            scope,
            seen,
            decision,
            offered,
        })
    }

    fn save(&self, state: &[u8], index: &[u8], now: u64) -> Result<()> {
        check(
            (1..=STATE).contains(&state.len()) && (1..=MAX).contains(&index.len()),
            "index_size",
        )?;
        let mut bytes = Vec::with_capacity(HEADER + state.len() + index.len() + TAIL);
        bytes.extend_from_slice(self.decision[2].as_str().ok_or("index_key")?.as_bytes());
        bytes.extend_from_slice(&now.to_le_bytes());
        bytes.extend_from_slice(&(state.len() as u32).to_le_bytes());
        bytes.extend_from_slice(state);
        bytes.extend_from_slice(index);
        let sum = hash(&bytes);
        bytes.extend_from_slice(sum.as_bytes());
        let stage = self.dir.join(format!(".{}.tmp", std::process::id()));
        let mut f = OpenOptions::new()
            .create_new(true)
            .mode(0o600)
            .write(true)
            .open(&stage)?;
        let result = f
            .write_all(&bytes)
            .and_then(|_| fs::rename(&stage, self.dir.join(SLOT)));
        if result.is_err() {
            let _ = fs::remove_file(stage);
        }
        Ok(result?)
    }

    pub(super) fn finish(self, root: &Path, reply: &Value, phases: &Value) -> Result<Value> {
        let expected = super::checked_source(&serde_json::to_vec(reply)?)?;
        let target = root.join("target");
        let state = read(&target.join("map.state"), STATE)?;
        let index = read(&target.join("map.scip"), MAX)?;
        let digest = hash(&index);
        let built = phases["indexed"].as_object().ok_or("index_phases")?;
        if built.is_empty() {
            check(self.offered.as_ref() == Some(&digest), "index_unobserved")?;
        }
        let record = json!([
            self.scope,
            self.seen,
            self.decision,
            phases,
            digest,
            self.offered,
            proof::run(&self.scope, true)?
        ]);
        verify(&record)?;
        check(
            expected["queries"] == phases["answers"] && phases["bytes"] == index.len(),
            "index_output",
        )?;
        self.save(&state, &index, seconds()?)?;
        Ok(json!([expected, record]))
    }
}

pub(in crate::native::duel) fn verify(record: &Value) -> Result<Value> {
    let [identity, seen, decision, phases, sum, offered, witness] =
        record.as_array().ok_or("index_receipt")?.as_slice()
    else {
        return Err("index_fields".into());
    };
    let reference = crate::record::record(ORIGINAL)?;
    let indexed = phases["indexed"].as_object().ok_or("index_build")?;
    check(
        identity[0] == reference["pins"][0]
            && identity[1] == reference["pins"][1]
            && identity[2] == hash(ORIGINAL)
            && decision == &select(identity, seen)?
            && crate::record::digest(sum)
            && *witness == proof::run(identity, false)?
            && if decision[3] == 0 {
                crate::record::digest(offered)
            } else {
                offered.is_null()
            }
            && phases["answers"] == reference["queries"]
            && phases["bytes"]
                .as_u64()
                .is_some_and(|v| (1..=MAX as u64).contains(&v))
            && phases["index"].is_u64()
            && phases["read"].is_u64()
            && if indexed.is_empty() {
                decision[3] == 0 && offered == sum
            } else {
                indexed.len() == 1 && indexed.get("wtn").is_some_and(Value::is_u64)
            },
        "index_replay",
    )?;
    Ok(
        json!(["scale","index",{"key":decision[2],"reason":decision[3],"reused":indexed.is_empty(),
        "queries":phases["answers"],"bytes":phases["bytes"],"index_us":phases["index"],"read_us":phases["read"],
        "sha256":sum,"proof":witness[0],"checked":witness[1],"source":"/ledger/raw/scale/0/2","skip_checks":false,"dispatch":false,"promote":false}]),
    )
}
