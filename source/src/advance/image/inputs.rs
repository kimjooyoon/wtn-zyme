use super::{Result, Value, hash, json, require};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeSet,
    fs::{File, OpenOptions},
    io::Read,
    os::unix::fs::OpenOptionsExt,
    path::Path,
};

macro_rules! sources {
    ($($name:literal),+ $(,)?) => {
        pub(crate) const DIRECT: &[(&str, &[u8])] = &[
            $(($name, include_bytes!(concat!("../../../../", $name)))),+
        ];
    };
}

sources!(
    "bridge/examples/review-cost.rs",
    "perf/src/meter.rs",
    "proof/ledger/award.smt2",
    "proof/ledger/checkpoint.smt2",
    "proof/ledger/discovery.smt2",
    "proof/ledger/discovery_order.smt2",
    "proof/ledger/floor.smt2",
    "source/src/advance/award/checkpoint.rs",
    "source/src/advance/award/discovery.rs",
    "source/src/advance/award/order.rs",
    "source/src/advance/award/series.rs",
    "source/src/advance/report.rs",
    "src/award/index.rs",
    "src/award/project.rs",
    "src/checkpoint/folded.rs",
    "src/checkpoint/generated.rs",
    "src/equivalence/folded.rs",
    "src/floor/generated.rs",
    "src/kernel/projector.rs",
    "src/kernel/projector/certify.rs",
    "tests/original/checkpoint.rs",
    "tests/original/discovery.rs",
    "tests/original/discovery_policy.rs",
    "tests/original/floor.rs",
    "tests/original/floor_rule.rs",
    "tests/original/review_rule.rs",
);

const MAX_BITCODE: u64 = 16 << 20;
const MAX_DEPENDENCIES: u64 = 64 << 10;
const ENTRY: &str = "bridge/examples/review-cost.rs";

pub(crate) fn input_id() -> Result<Value> {
    let rows = DIRECT
        .iter()
        .map(|&(p, b)| (p, b.len(), hash(b)))
        .collect::<Vec<_>>();
    Ok(json!([rows.len(), hash(&serde_json::to_vec(&rows)?)]))
}

fn name(raw: &str) -> Result<String> {
    let mut stack = vec!["bridge"];
    let mut parts = raw.split('/').peekable();
    while let Some(part) = parts.next() {
        if part == ".." {
            require(stack.pop().is_some(), "review_escape")?;
        } else {
            require(
                !part.is_empty() && part != "." && stack.len() < 16,
                "review_input_path",
            )?;
            stack.push(part);
            if parts.peek().is_some() {
                let prefix = stack.join("/") + "/";
                require(
                    DIRECT.iter().any(|(p, _)| p.starts_with(&prefix)),
                    "review_input_dir",
                )?;
            }
        }
    }
    Ok(stack.join("/"))
}

fn dependencies(raw: &[u8]) -> Result<()> {
    let mut files = BTreeSet::new();
    let mut targets = BTreeSet::new();
    let mut sources = None;
    for line in std::str::from_utf8(raw)?.lines().filter(|s| !s.is_empty()) {
        if let Some(input) = line.strip_suffix(':') {
            require(files.insert(input), "review_dep_repeat")?;
            continue;
        }
        let (output, names) = line.split_once(": ").ok_or("review_dep_line")?;
        let target = match output {
            "review.o" | "review.bc" | "review.d" => output,
            other => {
                let (_, tail) = other
                    .rsplit_once("/release/examples/review_cost-")
                    .ok_or("review_dep_target")?;
                require(
                    tail.len() == 16 && tail.bytes().all(|b| b.is_ascii_hexdigit()),
                    "review_dep_binary",
                )?;
                "executable"
            }
        };
        require(targets.insert(target), "review_target_repeat")?;
        require(*sources.get_or_insert(names) == names, "review_dep_drift")?;
    }
    let inputs = sources
        .ok_or("review_deps")?
        .split_ascii_whitespace()
        .collect::<Vec<_>>();
    require(
        targets.len() == 4
            && inputs.len() == DIRECT.len() + 1
            && inputs.len() == files.len()
            && inputs.iter().all(|s| files.remove(s)),
        "review_dep_set",
    )?;
    let mut paths = inputs.into_iter().map(name).collect::<Result<Vec<_>>>()?;
    paths.sort_unstable();
    require(
        paths.iter().filter(|p| *p == ENTRY).count() == 2,
        "review_entry",
    )?;
    paths.dedup();
    require(
        paths
            .iter()
            .map(String::as_str)
            .eq(DIRECT.iter().map(|(p, _)| *p)),
        "review_read_set",
    )
}

fn open(root: &Path, name: &str, limit: u64) -> Result<(File, u64)> {
    let mut path = root.to_owned();
    for dir in Path::new(name).parent().ok_or("review_path")?.iter() {
        path.push(dir);
        require(path.symlink_metadata()?.is_dir(), "review_input_link")?;
    }
    let f = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(root.join(name))?;
    let m = f.metadata()?;
    require(
        m.is_file() && (1..=limit).contains(&m.len()),
        "review_input_size",
    )?;
    Ok((f, m.len()))
}

fn direct(root: &Path) -> Result<()> {
    let mut buf = Vec::new();
    let (dep, size) = open(root, "bridge/review.d", MAX_DEPENDENCIES)?;
    dep.take(size + 1).read_to_end(&mut buf)?;
    require(buf.len() as u64 == size, "review_deps_changed")?;
    dependencies(&buf)?;
    for &(path, expected) in DIRECT {
        buf.clear();
        let (src, size) = open(root, path, expected.len() as u64)?;
        src.take(size + 1).read_to_end(&mut buf)?;
        require(
            expected == buf && buf.len() as u64 == size,
            "review_source_changed",
        )?;
    }
    Ok(())
}

fn bitcode(mut stream: impl Read, size: u64) -> Result<Value> {
    let mut block = [0u8; 16384];
    require((24..=MAX_BITCODE).contains(&size), "review_bc_size")?;
    stream.read_exact(&mut block[..24])?;
    let magic = b"BC\xc0\xde";
    let payload = u32::from_le_bytes(block[12..16].try_into()?) as u64;
    let wrapped = &block[..4] == b"\xde\xc0\x17\x0b"
        && block[4..8] == [0; 4]
        && block[8..12] == 20u32.to_le_bytes()
        && (4..=size - 20).contains(&payload)
        && size - 20 - payload < 16
        && &block[20..24] == magic;
    require(&block[..4] == magic || wrapped, "review_bc_format")?;
    let mut h = Sha256::new();
    h.update(&block[..24]);
    let mut n = 24;
    while n < size {
        let len = (size - n).min(block.len() as u64) as usize;
        stream.read_exact(&mut block[..len])?;
        h.update(&block[..len]);
        n += len as u64;
    }
    require(stream.read(&mut block[..1])? == 0, "review_bc_changed")?;
    Ok(json!([size, hex::encode(h.finalize())]))
}

pub(crate) fn capture(root: &Path) -> Result<Value> {
    require(
        root.is_absolute() && root.symlink_metadata()?.is_dir(),
        "review_source_root",
    )?;
    direct(root)?;
    let (file, size) = open(root, "bridge/review.bc", MAX_BITCODE)?;
    Ok(json!([input_id()?, bitcode(file, size)?]))
}

pub(super) fn verify(row: &Value) -> Result<()> {
    let [inputs, code] = row.as_array().ok_or("review_stages")?.as_slice() else {
        return Err("review_stages".into());
    };
    require(
        *inputs == input_id()?
            && code.as_array().is_some_and(|p| p.len() == 2)
            && code[0]
                .as_u64()
                .is_some_and(|n| (24..=MAX_BITCODE).contains(&n))
            && crate::record::digest(&code[1])
            && code[1] != hash(&[]),
        "review_stages",
    )
}

#[cfg(test)]
mod tests;
