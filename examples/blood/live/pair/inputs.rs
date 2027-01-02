use super::*;

const ORDER: &str = "ecosystem/equivalence/order";
const CHOICE: &str = "proof/induction/choice";
const APPROVAL: &str = "proof/induction/approval";

fn copy(to: &Path, from: &str, files: &[&str]) -> Result<()> {
    for name in files {
        let input = Path::new(from).join(name);
        if !input.symlink_metadata()?.is_file() {
            return Err("fixture_type".into());
        }
        fs::copy(input, to.join(name))?;
    }
    Ok(())
}

fn data(to: &Path, file: &str, v: &Value) -> Result<()> {
    if v.is_null() {
        return Err("missing_input".into());
    }
    fs::write(to.join(file), serde_json::to_vec(v)?)?;
    Ok(())
}

fn definitions(wanted: &[&str]) -> Result<String> {
    let mut missing = std::collections::BTreeSet::from_iter(wanted.iter().copied());
    let mut out = String::new();
    for src in ["src/checks.rs", "src/checks/choice.rs"] {
        let source = fs::read_to_string(src)?;
        let mut active = false;
        for line in source.lines() {
            if let Some(&key) = wanted.iter().find(|&&s| line.starts_with(s)) {
                if active || !missing.remove(key) {
                    return Err("duplicate_definition".into());
                }
                active = true;
            }
            if active {
                out.push_str(line);
                out.push('\n');
                active = line != "}";
            }
        }
        if active {
            return Err("definition_end".into());
        }
    }
    if !missing.is_empty() {
        return Err("missing_definition".into());
    }
    Ok(out)
}

fn part<'a>(text: &'a str, start: &str, end: &str) -> Result<&'a str> {
    let i = text.find(start).ok_or("missing_start")?;
    if text.matches(start).count() != 1 || text.matches(end).count() != 1 {
        return Err("ambiguous_section".into());
    }
    Ok(text[i..].split_once(end).ok_or("missing_end")?.0)
}

fn unique<'a>(iter: impl Iterator<Item = &'a Value>) -> Result<&'a Value> {
    let mut rows = iter;
    let first = rows.next().ok_or("missing_record")?;
    if rows.next().is_some() {
        return Err("ambiguous_record".into());
    }
    Ok(first)
}

fn approval(stage: &Path, dir: &Path, confirmed: &[Value]) -> Result<()> {
    copy(dir, APPROVAL, &["runner.rs", "harness.rs", "fixture.in"])?;
    copy(dir, "src/checks/choice", &["purchase.rs"])?;
    fs::copy("fixtures/buyer-open-25.bin", dir.join("opening.bin"))?;
    let order = stage.join(ORDER);
    fs::create_dir_all(&order)?;
    copy(
        &order,
        ORDER,
        &[
            "received.span.json",
            "received.sequence.json",
            "received.sequence.cases.json",
            "received.purchase.cases.json",
        ],
    )?;
    let receipt = unique(confirmed.iter().filter(|x| x["batch"][2][3] == json!([25])))?;
    let prior = unique(
        confirmed
            .iter()
            .filter_map(|x| x["batch"][4].as_array())
            .flatten()
            .filter(|x| x[0] == 24),
    )?;
    data(dir, "prior.json", prior)?;
    data(dir, "receipt.json", receipt)?;
    let rows = load("proof/induction/choice/observed.json")?;
    let choices = rows["rows"]
        .as_array()
        .ok_or("rows")?
        .iter()
        .filter(|x| x[1] == 25)
        .collect::<Vec<_>>();
    if choices.len() != 2 {
        return Err("choice_count".into());
    }
    data(dir, "choices.json", &json!(choices))?;
    data(
        dir,
        "program.json",
        &load("proof/induction/choice/scope.json")?["program"],
    )?;
    let glue = definitions(&[
        "pub(crate) fn schema(",
        "fn list(",
        "fn n(",
        "fn pin(",
        "fn parse(",
        "fn keys(",
        "macro_rules! order ",
    ])?;
    fs::write(dir.join("glue.rs"), glue)?;
    let runner = fs::read_to_string(format!("{CHOICE}/runner.rs"))?;
    let selector = [
        part(&runner, "type Row = ", "fn grid(")?,
        part(&runner, "fn numbers(", "fn spec(")?,
    ]
    .concat();
    fs::write(dir.join("selector.rs"), selector)?;
    let source = fs::read_to_string(format!("{CHOICE}/history.rs"))?;
    fs::write(
        dir.join("history.rs"),
        source.split_once("fn generated(").ok_or("history")?.0,
    )?;
    Ok(())
}

pub(super) fn prepare(stage: &Path, key: &str) -> Result<()> {
    let dir = stage.join(key);
    fs::create_dir_all(dir.join("checks"))?;
    fs::create_dir(stage.join("ordered"))?;
    let manifest = fs::read_to_string("Cargo.toml")?;
    let base = manifest.split_once("[[example]]").ok_or("manifest")?.0;
    fs::write(
        stage.join("Cargo.toml"),
        format!("{base}\n[workspace]\n[[bin]]\nname=\"zyme-{key}\"\npath=\"{key}/runner.rs\"\n"),
    )?;
    copy(stage, ".", &["Cargo.lock"])?;
    copy(
        &stage.join("ordered"),
        "proof/induction/ordered",
        &["wire.rs"],
    )?;
    copy(&dir.join("checks"), "src/checks", &["graph.json"])?;
    copy(&dir, CHOICE, &["packet.in", "template.in"])?;
    data(
        &dir,
        "clock.json",
        &load(&format!("{ORDER}/received.cases.json"))?["clock"],
    )?;
    let source = definitions(&[
        "pub(crate) fn schema(",
        "fn list(",
        "fn n(",
        "fn pin(",
        "fn positive(",
        "fn trace(",
        "fn resolved_peak(",
        "fn same_work(",
    ])?;
    fs::write(dir.join("extracted.rs"), source)?;
    if key == "approval" {
        let data = load("src/checks/confirmation.json")?;
        return approval(stage, &dir, data.as_array().ok_or("confirmation")?);
    }
    copy(&dir, CHOICE, &["runner.rs", "history.rs"])?;
    copy(&dir, "src/checks", &["confirmation.json"])?;
    let mut inputs = Vec::new();
    for term in ["purchase", "confirm", "span", "follow", "sequence"] {
        let v = load(&format!("{ORDER}/received.{term}.cases.json"))?;
        inputs.push(json!([v["v"], v["bench"], v["terms"][0]]));
    }
    data(&dir, "input.json", &json!(inputs))
}
