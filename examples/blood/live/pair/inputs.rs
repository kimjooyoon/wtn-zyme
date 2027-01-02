use super::outputs::{Op, Product, outputs};
use super::*;

fn data(to: &Path, v: &Value) -> Result<()> {
    if v.is_null() {
        return Err("missing_input".into());
    }
    fs::write(to, serde_json::to_vec(v)?)?;
    Ok(())
}

fn definitions(sources: &[String], wanted: &[&str]) -> Result<String> {
    let mut missing = std::collections::BTreeSet::from_iter(wanted.iter().copied());
    let mut out = String::new();
    for src in sources {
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

fn produce(stage: &Path, input: Product) -> Result<()> {
    let file = stage.join(input.dest);
    fs::create_dir_all(file.parent().ok_or("parent")?)?;
    if file.try_exists()? {
        return Err("duplicate_output".into());
    }
    for source in &input.sources {
        if !fs::symlink_metadata(source)?.is_file() {
            return Err("fixture_type".into());
        }
    }
    let src = input.sources.first().ok_or("input")?;
    let text = match input.op {
        Op::Copy => {
            fs::copy(src, file)?;
            return Ok(());
        }
        Op::Clock => return data(&file, &load(src)?["clock"]),
        Op::Grid => {
            let mut rows = Vec::new();
            for source in &input.sources {
                let v = load(source)?;
                rows.push(json!([v["v"], v["bench"], v["terms"][0]]));
            }
            return data(&file, &json!(rows));
        }
        Op::Receipt | Op::Prior => {
            let entries = load(src)?;
            let confirmed = entries.as_array().ok_or("confirmation")?;
            let row = if input.op == Op::Receipt {
                unique(confirmed.iter().filter(|x| x["batch"][2][3] == json!([25])))?
            } else {
                unique(
                    confirmed
                        .iter()
                        .filter_map(|x| x["batch"][4].as_array())
                        .flatten()
                        .filter(|x| x[0] == 24),
                )?
            };
            return data(&file, row);
        }
        Op::Cases => {
            let rows = load(src)?;
            let choices = rows["rows"]
                .as_array()
                .ok_or("rows")?
                .iter()
                .filter(|x| x[1] == 25)
                .collect::<Vec<_>>();
            if choices.len() != 2 {
                return Err("choice_count".into());
            }

            return data(&file, &json!(choices));
        }
        Op::Program => return data(&file, &load(src)?["program"]),
        Op::Glue => definitions(
            &input.sources,
            &[
                "pub(crate) fn schema(",
                "fn list(",
                "fn n(",
                "fn pin(",
                "fn parse(",
                "fn keys(",
                "macro_rules! order ",
            ],
        )?,
        Op::Extract => definitions(
            &input.sources,
            &[
                "pub(crate) fn schema(",
                "fn list(",
                "fn n(",
                "fn pin(",
                "fn positive(",
                "fn trace(",
                "fn resolved_peak(",
                "fn same_work(",
            ],
        )?,

        Op::Selector => {
            let runner = fs::read_to_string(src)?;
            [
                part(&runner, "type Row = ", "fn grid(")?,
                part(&runner, "fn numbers(", "fn spec(")?,
            ]
            .concat()
        }
        Op::History => fs::read_to_string(src)?
            .split_once("fn generated(")
            .ok_or("history")?
            .0
            .to_owned(),
    };
    fs::write(file, text)?;
    Ok(())
}

pub(super) fn prepare(stage: &Path, key: &str) -> Result<()> {
    let manifest = fs::read_to_string("Cargo.toml")?;
    let base = manifest.split_once("[[example]]").ok_or("manifest")?.0;
    fs::write(
        stage.join("Cargo.toml"),
        format!("{base}\n[workspace]\n[[bin]]\nname=\"zyme-{key}\"\npath=\"{key}/runner.rs\"\n"),
    )?;
    fs::copy("Cargo.lock", stage.join("Cargo.lock"))?;
    for item in outputs(key).ok_or("stage_scope")? {
        produce(stage, item)?;
    }
    Ok(())
}
