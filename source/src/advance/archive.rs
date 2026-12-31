use super::{
    Bytes,
    remote::{self, BRANCHES, Run, number},
    require,
};
use crate::{Result, Value, hash, json};
use flate2::bufread::DeflateDecoder;
use rawzip::{CompressionMethod as Method, ZipArchive};
use std::{collections::BTreeSet, io::Read};

const MAX: usize = 8 << 20;
include!("report.rs");
pub(super) const AWARD: &str = "review-cost.json";

pub(super) fn select(run: &Run, list: &Value) -> Result<(Value, usize)> {
    choose(run, list, 0)
}
pub(super) fn choose(run: &Run, list: &Value, index: u8) -> Result<(Value, usize)> {
    let entries = list["artifacts"].as_array().ok_or("artifacts")?;
    let mut ids = BTreeSet::new();
    let mut result = None;
    require(list["total_count"] == entries.len(), "pagination")?;
    for item in entries {
        let id = number(&item["id"])?;
        require(ids.insert(id), "duplicate_artifact")?;
        if !["z", "l"]
            .iter()
            .any(|lane| item["name"] == format!("z5-{lane}{index}-{}", run.attempt))
        {
            continue;
        }
        let owner = &item["workflow_run"];
        let size = number(&item["size_in_bytes"])? as usize;
        let digest = item["digest"]
            .as_str()
            .and_then(|s| s.strip_prefix("sha256:"))
            .ok_or("digest")?;
        require(
            result.is_none()
                && item["expired"] == false
                && size < MAX
                && owner["head_branch"] == BRANCHES[run.lane]
                && owner["id"] == run.id
                && owner["head_sha"] == run.sha
                && owner["repository_id"] == run.repo
                && owner["head_repository_id"] == run.repo
                && digest.len() == 64
                && digest
                    .bytes()
                    .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase()),
            "receipt",
        )?;
        result = Some((json!([id, item["digest"], item["name"]]), size));
    }
    result.ok_or("no_receipt".into())
}

pub(super) fn limit(name: &str) -> Option<usize> {
    match name {
        "62.json" | "plan-observations.json" => Some(MAX),
        "plan.json" | "gate.json" | "checkpoint.json" => Some(2 << 20),
        "fixtures.json" | "resale.json" | "resale-proof.json" => Some(65536),
        "stream-gate.json" | "bundle-gate.json" => Some(131072),
        AWARD => Some(REPORT_LIMIT),
        _ => None,
    }
}

pub(super) fn unpack(raw: &[u8]) -> Result<Bytes> {
    unpack_with(raw, limit)
}
pub(super) fn unpack_with(raw: &[u8], limits: impl Fn(&str) -> Option<usize>) -> Result<Bytes> {
    require(raw.len() < MAX, "archive")?;
    let zip = ZipArchive::from_slice(raw)?;
    let mut items = zip.entries();
    let mut names = BTreeSet::new();
    let mut files = Bytes::new();
    while let Some(item) = items.next_entry()? {
        let name = std::str::from_utf8(item.file_path().as_bytes())?;
        require(
            !name.is_empty()
                && name.len() <= 128
                && names.len() < 256
                && name.as_bytes()[0].is_ascii_alphanumeric()
                && name
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || b"_.-".contains(&c))
                && names.insert(name),
            "member",
        )?;
        let Some(max) = limits(name) else { continue };
        let size = item.uncompressed_size_hint();
        require(size > 0 && size <= max as u64, "member_size")?;
        let local = zip.get_entry(item.wayfinder())?;
        let mut data = Vec::with_capacity(size as usize);
        let reader: Box<dyn Read + '_> = match item.compression_method() {
            Method::DEFLATE => Box::new(DeflateDecoder::new(local.data())),
            Method::STORE => Box::new(local.data()),
            _ => return Err("compression".into()),
        };
        local
            .verifying_reader(reader)
            .take(size + 1)
            .read_to_end(&mut data)?;
        require(data.len() as u64 == size, "payload")?;
        files.insert(name.to_owned(), data);
    }
    require(names.len() as u64 == zip.entries_hint(), "directory")?;
    Ok(files)
}

pub(super) fn load(run: &Run) -> Result<(Value, Bytes)> {
    require(run.state == "success", "status")?;
    let list = remote::json_api(&format!("runs/{}/artifacts", run.id))?;
    let entry = select(run, &list)?;
    fetch(entry, unpack)
}

pub(super) fn fetch(
    (artifact, size): (Value, usize),
    decode: impl FnOnce(&[u8]) -> Result<Bytes>,
) -> Result<(Value, Bytes)> {
    let raw = remote::api(&format!("artifacts/{}/zip", artifact[0]), size)?;
    require(
        raw.len() == size && artifact[1] == format!("sha256:{}", hash(&raw)),
        "archive_digest",
    )?;
    Ok((artifact, decode(&raw)?))
}
