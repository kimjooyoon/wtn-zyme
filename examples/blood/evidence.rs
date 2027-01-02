use super::*;
use std::collections::BTreeMap;

pub(super) fn fingerprint(index: &Value) -> Result<Value> {
    let mut keys: Vec<&str> = index["modules"]
        .as_array()
        .ok_or("module_list")?
        .iter()
        .map(|v| v.as_str().ok_or("module"))
        .collect::<std::result::Result<_, _>>()?;
    keys.sort();
    let mut names: Vec<(&str, &str)> = vec![];
    for pair in index["roots"].as_array().ok_or("roots")? {
        names.push((
            pair[0].as_str().ok_or("origin")?,
            pair[1].as_str().ok_or("theorem")?,
        ));
    }
    names.sort();
    let sha = hex::encode(Sha256::digest(serde_json::to_vec(&(&keys, &names))?));
    Ok(json!([keys.len(), names.len(), sha]))
}

fn baseline() -> Result<BTreeMap<String, Value>> {
    let mut set = BTreeMap::new();
    for row in fs::read_to_string("ci/blood/coverage")?.lines() {
        let (id, value) = row.split_once(' ').ok_or("row")?;
        if set
            .insert(id.to_owned(), serde_json::from_str(value)?)
            .is_some()
        {
            return Err("duplicate_scope".into());
        }
    }
    Ok(set)
}

pub(super) fn check(rows: &[(String, Value)], all: bool, out: &Path) -> Result<()> {
    let mut candidate = fs::File::create_new(out.join("coverage"))?;
    for (id, value) in rows {
        writeln!(candidate, "{id} {value}")?;
    }
    let old = baseline()?;
    let delta: Vec<_> = rows
        .iter()
        .filter(|(id, value)| old.get(id) != Some(value))
        .map(|(id, _)| id.as_str())
        .collect();
    if !delta.is_empty() || all && rows.len() != old.len() {
        return Err(format!("review_coverage {delta:?} {} {}", old.len(), rows.len()).into());
    }
    Ok(())
}

pub(super) fn index(path: &Path, pin: &str) -> Result<Value> {
    let file = fs::File::open(path.join("index.json"))?;
    if !file.metadata()?.is_file() || file.metadata()?.len() > 2_097_152 {
        return Err("index_size".into());
    }
    let mut data = Vec::new();
    file.take(2_097_153).read_to_end(&mut data)?;
    if data.len() > 2_097_152 || hex::encode(Sha256::digest(&data)) != pin {
        return Err("pin".into());
    }
    let r: Value = serde_json::from_slice(&data)?;
    if r["v"] != 1 || r["kernel"] != KERNEL {
        return Err("kernel".into());
    }
    roots(&r)?;
    Ok(r)
}

pub(super) fn search(path: &Path, pin: &str, term: &str, offset: usize) -> Result<Value> {
    if term.len() > 128 {
        return Err("query".into());
    }
    let index = index(path, pin)?;
    let rows: Vec<_> = index["roots"]
        .as_array()
        .ok_or("roots")?
        .iter()
        .filter(|a| a[1].as_str().is_some_and(|s| s.contains(term)))
        .collect();
    let mut page: Vec<_> = rows.get(offset..).ok_or("offset")?.iter().take(4).collect();
    loop {
        let end = offset + page.len();
        let view = json!({"v":1,"scope":index["scope"],"columns":["module","theorem"],"rows":page,
            "total":rows.len(),"next":(end<rows.len()).then_some(end),"status":"index_only","authority":[]});
        if view.to_string().len() < 512 {
            return Ok(view);
        }
        if page.len() <= 1 {
            return Err("root_size".into());
        }
        page.pop();
    }
}

pub(super) fn controls(base: &Path, packet: &Path, report: &Value) -> Result<()> {
    let mut bytes = fs::read(packet)?;
    if bytes.pop() != Some(b'\n') {
        return Err("ending".into());
    }
    let k = bytes.iter().rposition(|b| *b == b'\n').ok_or("record")? + 1;
    let mut record: Value = serde_json::from_slice(&bytes[k..])?;
    if !record["thm"]["type"].is_number() {
        return Err("thm".into());
    }
    record["thm"]["value"] = record["thm"]["type"].clone();
    bytes.truncate(k);
    writeln!(&mut bytes, "{record}")?;
    let altered = base.join("control.ndjson");
    fs::write(&altered, &bytes)?;
    let root = roots(report)?[0];
    for (path, label, code) in [
        (packet, "Zyme.notPresent", "missing_theorem"),
        (altered.as_path(), root, "TypeMismatch"),
    ] {
        let result = Command::new(base.join("blood-lean"))
            .arg("replay")
            .arg(path)
            .arg(label)
            .stdin(Stdio::null())
            .output()?;
        let v: Value = serde_json::from_slice(&result.stdout)?;
        if result.status.code() != Some(1)
            || v["engine"] != "kernel"
            || v["status"] != "rejected"
            || v["code"] != code
        {
            return Err(format!("control {code}").into());
        }
    }
    Ok(())
}
