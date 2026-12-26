const LIST: &str = "ci/reads.json";
const TRIAL: &str = "ci/trial-reads.json";
const ENTRY: &str = "examples/wtn-zyme-trial.rs";
fn inputs(bin: &str, entry: &str) -> R<BTreeSet<String>> {
    let text =
        String::from_utf8(read(&format!("{bin}.d"))?.ok_or((11, 0))?).map_err(|_| (13, 0))?;
    let root = std::env::current_dir().map_err(|_| (11, 0))?;
    let (target, deps) = text.trim_end().split_once(": ").ok_or((13, 0))?;
    if Path::new(&target.replace("\\ ", " ")) != root.join(bin) {
        return Err((36, 0));
    }
    let mut set = BTreeSet::new();
    for field in deps.replace("\\ ", "\0").split_ascii_whitespace() {
        let name = field.replace('\0', " ");
        let rel = Path::new(&name)
            .strip_prefix(&root)
            .map_err(|_| (36, 0))?
            .to_str()
            .ok_or((13, 0))?;
        validate_input(rel)?;
        safe(rel)?;
        if !(rel == entry
            || rel.ends_with(".json")
            || rel.ends_with(".lean")
            || rel.starts_with("src/") && rel.ends_with(".rs"))
            || !Path::new(rel).is_file()
            || !set.insert(rel.to_owned())
        {
            return Err((36, set.len()));
        }
    }
    if !set.contains("src/lib.rs") || !set.contains(entry) {
        return Err((36, 0));
    }
    Ok(set)
}
fn trial_inputs(required: &mut BTreeSet<String>) -> R<String> {
    let policy = FilePlan::load(TRIAL)?;
    policy.require()?;
    let bytes = policy.actual.ok_or((11, 0))?;
    let doc = layout::parse(&bytes)?.data;
    if doc["entry"] != ENTRY
        || doc["source"] != LIST
        || doc.as_object().is_none_or(|map| map.len() != 3)
    {
        return Err((36, 0));
    }
    let mut last = "";
    for item in super::array(&doc["exclude"], 0)? {
        let path = item.as_str().ok_or((13, 0))?;
        if path <= last
            || !path.starts_with("src/")
            || !path.ends_with(".rs")
            || !required.remove(path)
        {
            return Err((36, 0));
        }
        last = path;
    }
    if required.contains("src/main.rs") || !required.insert(ENTRY.to_owned()) {
        return Err((36, 0));
    }
    Ok(pin(&bytes))
}
fn audit(out: &mut impl Write, scope: &str, bind: Option<&str>) -> R<()> {
    let plan = FilePlan::load(LIST)?;
    plan.require()?;
    let mut required: BTreeSet<String> = match &plan.actual {
        None => BTreeSet::new(),
        Some(buf) => {
            let names: BTreeSet<String> = serde_json::from_slice(buf).map_err(|_| (13, 0))?;
            if layout::parse(buf)?.data != json!(names) {
                return Err((36, 0));
            }
            names
        }
    };
    let (bin, entry) = match scope {
        "compiler" => ("target/debug/wtn-zyme", "src/main.rs"),
        "trial" => ("target/debug/examples/wtn-zyme-trial", ENTRY),
        "bundle" => ("target/trial-build/release/examples/wtn-zyme-trial", ENTRY),
        _ => return Err((27, 0)),
    };
    let actual = inputs(bin, entry)?;
    let projection = if entry == ENTRY {
        Some(trial_inputs(&mut required)?)
    } else {
        None
    };
    let hash = pin(&serde_json::to_vec(&actual).unwrap());
    if let Some(grant) = bind {
        if projection.is_some() || hash != grant {
            return Err((36, 0));
        }
        let edge = plan.apply(Some(&json!(actual)), None)?;
        return writeln!(out, "{edge}").map_err(|_| (11, 0));
    }
    let missing: Vec<_> = required.difference(&actual).collect();
    let extra: Vec<_> = actual.difference(&required).collect();
    let ok = required == actual;
    let next = if ok {
        json!([20, "check"])
    } else if projection.is_some() {
        json!([20, "view", TRIAL, "/exclude"])
    } else {
        json!([20, "bind", hash])
    };
    let mut report = json!({"ok":ok,"source":LIST,"count":actual.len(),"missing":missing,"extra":extra,"digest":hash,"next":next});
    if let Some(id) = projection {
        report["projection"] = json!([TRIAL, id, scope]);
    }
    writeln!(out, "{report}").map_err(|_| (11, 0))?;
    if !ok {
        return Err((36, missing.len() + extra.len()));
    }
    Ok(())
}
