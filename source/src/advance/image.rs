use super::{Result, Value, hash, json, require};
use object::{Architecture, BinaryFormat, Object, ObjectSection, SectionKind};
use sha2::{Digest, Sha256};
pub(crate) mod inputs;

const GROUPS: [&str; 10] = [
    "text", "rodata", "data", "reloc", "unwind", "link", "build_id", "comment", "other", "outside",
];
const N: usize = GROUPS.len();
pub(crate) const OBJECT_LIMIT: u64 = 8 << 20;

pub(super) fn binding(build: &Value, origin: &Value, bytes: u64, digest: &Value) -> Result<String> {
    let [sha, run, attempt] = origin.as_array().ok_or("review_run")?.as_slice() else {
        return Err("review_run".into());
    };
    require(
        sha.as_str().is_some_and(crate::span::revision)
            && run.as_u64().is_some_and(|n| n != 0)
            && attempt.as_u64().is_some_and(|n| n != 0)
            && (1..=OBJECT_LIMIT).contains(&bytes)
            && crate::record::digest(digest)
            && *digest != hash(&[])
            && *digest != build[0],
        "review_object",
    )?;
    Ok(hash(&serde_json::to_vec(&(
        "wtn-zyme/review-object/1",
        origin,
        &build[0],
        &build[1],
        &build[2],
        &build[3],
        bytes,
        digest,
    ))?))
}

pub(crate) fn capture_build(
    image: &[u8],
    object: &[u8],
    recipe: &Value,
    host: &Value,
    origin: &Value,
    trace: &Value,
) -> Result<Value> {
    use object::ObjectKind;
    let file = object::File::parse(object)?;
    let exe = object::File::parse(image)?;
    require(
        file.kind() == ObjectKind::Relocatable
            && matches!(exe.kind(), ObjectKind::Executable | ObjectKind::Dynamic)
            && file.format() == exe.format()
            && file.architecture() == Architecture::Aarch64
            && file.is_little_endian()
            && file.is_64()
            && file
                .sections()
                .any(|s| s.kind() == SectionKind::Text && s.size() > 0),
        "review_relocatable",
    )?;
    let mut build = json!([hash(image), recipe, host, capture(image)?, null]);
    attach(
        &mut build,
        origin,
        object.len() as u64,
        json!(hash(object)),
        trace,
    )?;
    Ok(build)
}

pub(super) fn attach(
    build: &mut Value,
    origin: &Value,
    bytes: u64,
    digest: Value,
    trace: &Value,
) -> Result<()> {
    inputs::verify(trace)?;
    let id = binding(build, origin, bytes, &digest)?;
    build[4] = json!([2, bytes, digest, traced(&id, trace)?, trace]);
    Ok(())
}

fn traced(id: &str, trace: &Value) -> Result<String> {
    Ok(hash(&serde_json::to_vec(&(
        "wtn-zyme/review-object/2",
        id,
        trace,
    ))?))
}

pub(super) fn verify_object(build: &Value, origin: &Value) -> Result<()> {
    let Some(proof) = build.get(4) else {
        return Ok(());
    };
    let [version, bytes, digest, id, extra @ ..] =
        proof.as_array().ok_or("review_object")?.as_slice()
    else {
        return Err("review_object".into());
    };
    let n = bytes.as_u64().ok_or("review_object")?;
    let raw = binding(build, origin, n, digest)?;
    let expected = match (version.as_u64(), extra) {
        (Some(1), []) => raw,
        (Some(2), [trace]) => {
            inputs::verify(trace)?;
            traced(&raw, trace)?
        }
        _ => return Err("review_object_version".into()),
    };
    require(*id == expected, "review_object_binding")
}

fn group(name: &[u8], kind: SectionKind) -> usize {
    match name {
        b".note.gnu.build-id" => 6,
        b".comment" => 7,
        b".eh_frame" | b".eh_frame_hdr" | b".gcc_except_table" | b"__eh_frame"
        | b"__unwind_info" => 4,
        b".dynamic" | b".dynstr" | b".dynsym" | b".plt" | b".got" | b".got.plt" | b"__stubs"
        | b"__got" => 5,
        _ if name.starts_with(b".rel") => 3,
        _ => match kind {
            SectionKind::Text => 0,
            SectionKind::ReadOnlyData | SectionKind::ReadOnlyString => 1,
            SectionKind::Data | SectionKind::Tls => 2,
            _ => 8,
        },
    }
}

pub(crate) fn capture(raw: &[u8]) -> Result<Value> {
    let file = object::File::parse(raw)?;
    require(
        file.architecture() == Architecture::Aarch64 && file.is_little_endian() && file.is_64(),
        "review_arch",
    )?;
    let format = match file.format() {
        BinaryFormat::Elf => "elf",
        BinaryFormat::MachO => "mach",
        _ => return Err("review_format".into()),
    };
    let mut ranges = Vec::new();
    for section in file.sections() {
        if let Some((offset, len)) = section.file_range()
            && len != 0
        {
            require(ranges.len() < 256, "review_sections")?;
            ranges.push((offset, len, group(section.name_bytes()?, section.kind())));
        }
    }
    partition(raw, format, &mut ranges)
}

fn partition(raw: &[u8], format: &str, ranges: &mut [(u64, u64, usize)]) -> Result<Value> {
    ranges.sort_unstable();
    let mut at = 0;
    let mut sums = [0u64; N];
    let mut states = [(); N].map(|_| Sha256::new());
    let mut feed = |i: usize, a: u64, b: u64| {
        sums[i] += b - a;
        states[i].update(&raw[a as usize..b as usize]);
    };
    let size = raw.len() as u64;
    for &(offset, len, i) in ranges.iter() {
        require(
            offset >= at && offset < size && len > 0 && len <= size - offset && i < N - 1,
            "review_range",
        )?;
        feed(N - 1, at, offset);
        at = offset + len;
        feed(i, offset, at);
    }
    feed(N - 1, at, size);
    let rows: Vec<_> = sums
        .into_iter()
        .zip(states)
        .map(|(n, h)| (n, hex::encode(h.finalize())))
        .collect();
    let result = json!([1, format, size, hash(&serde_json::to_vec(ranges)?), rows]);
    check(&result)?;
    Ok(result)
}

pub(super) fn check(profile: &Value) -> Result<()> {
    let [v, format, size, layout, rows] = profile.as_array().ok_or("review_sections")?.as_slice()
    else {
        return Err("review_sections".into());
    };
    let rows = rows.as_array().ok_or("review_parts")?;
    require(
        *v == 1
            && matches!(format.as_str(), Some("elf" | "mach"))
            && crate::record::digest(layout)
            && rows.len() == N,
        "review_layout",
    )?;
    let mut total = 0u64;
    let empty = hash(&[]);
    for (i, row) in rows.iter().enumerate() {
        let [len, digest] = row.as_array().ok_or("review_part")?.as_slice() else {
            return Err("review_part".into());
        };
        let n = len.as_u64().ok_or("review_part")?;
        require(
            crate::record::digest(digest)
                && (n == 0) == (*digest == empty)
                && (n != 0 || (i != 0 && i != N - 1)),
            "review_part",
        )?;
        total = total.checked_add(n).ok_or("review_total")?;
    }
    require(*size == total, "review_total")
}

pub(super) fn drift(
    a: &Value,
    b: &Value,
    sizes: [u64; 2],
    fields: &mut Vec<&'static str>,
) -> Result<Option<Vec<&'static str>>> {
    for (i, name) in ["cpu", "rustc", "cfg", "cargo", "cc", "kernel", "flags"]
        .into_iter()
        .enumerate()
    {
        if a[2][i] != b[2][i] {
            fields.push(name);
        }
    }
    if a[1] != b[1] {
        fields.push("recipe");
    }
    if a[4][4][0] != b[4][4][0] {
        fields.push("compiler_inputs");
    }
    if a[4][4][1] != b[4][4][1] {
        fields.push("llvm_bitcode");
    }
    if a[4][1] != b[4][1] || a[4][2] != b[4][2] {
        fields.push("compiler_object");
    }
    if a[0] != b[0] {
        fields.push("executable");
    }
    if sizes[0] != sizes[1] {
        fields.push("image_B");
    }
    let parts = changed(a, b, sizes)?;
    if a[0] == b[0] && parts.as_ref().is_some_and(|keys| !keys.is_empty()) {
        fields.push("image_parts");
    }
    Ok(parts)
}

fn changed(a: &Value, b: &Value, sizes: [u64; 2]) -> Result<Option<Vec<&'static str>>> {
    for (build, size) in [a, b].into_iter().zip(sizes) {
        if let Some(value) = build.get(3) {
            require(value[2] == size, "review_part_size")?;
        }
    }
    let (x, y) = match (a.get(3), b.get(3)) {
        (None, None) => return Ok(None),
        (Some(x), Some(y)) => (x, y),
        _ => return Ok(Some(vec!["missing"])),
    };
    let mut keys = Vec::new();
    if x[1] != y[1] {
        keys.push("format");
    }
    if x[3] != y[3] {
        keys.push("layout");
    }
    for (i, field) in GROUPS.into_iter().enumerate() {
        if x[4][i] != y[4][i] {
            keys.push(field);
        }
    }
    if a[0] != b[0] && keys.is_empty() {
        keys.push("unclassified");
    }
    Ok(Some(keys))
}

#[cfg(test)]
mod tests;
