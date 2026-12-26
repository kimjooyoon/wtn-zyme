use crate::{Data, Graph, Result, Value, git::File, json};
use std::collections::BTreeMap;

fn owner(manifest: &str) -> Option<&str> {
    let (repo, name) = manifest.split_once("/spec/")?;
    (!repo.contains('/')
        && !name.contains('/')
        && (name == "attacks.txt" || name.ends_with("-attacks.txt")))
    .then_some(repo)
}

impl Graph {
    pub fn cases(&self, key: &Value) -> Option<Vec<Value>> {
        let (file, line) = match key.as_array()?.as_slice() {
            [p] => (p.as_str()?, None),
            [p, at] => (p.as_str()?, Some(usize::try_from(at.as_u64()?).ok()?)),
            _ => return None,
        };
        let size = self.files.get(file)?.lines;
        if line.is_some_and(|n| n == 0 || n > size) {
            return None;
        }
        let prefix = format!("{}/spec/", file.split_once('/')?.0);
        for (source, _) in self
            .files
            .range(prefix.clone()..)
            .take_while(|(s, _)| s.starts_with(&prefix))
        {
            if owner(source).is_none() {
                continue;
            }
            let first = (source.clone(), "case".to_owned(), String::new());
            let (a, rel, _) = self.data.edges.range(first..).next()?;
            if a != source
                || rel != "case"
                || self
                    .data
                    .faults
                    .iter()
                    .any(|(at, _, _)| at.split('#').next() == Some(source))
            {
                return None;
            }
        }
        let mut rows = vec![];
        for (case, rel, target) in &self.data.edges {
            if target != file || !matches!(rel.as_str(), "edits" | "edits_first" | "appends") {
                continue;
            }
            let span = self
                .data
                .defs
                .get(case)?
                .iter()
                .find(|(name, _, _)| name == file)
                .map(|(_, a, b)| [*a, *b]);
            if line.is_none_or(|n| span.is_some_and(|[a, b]| (a..=b).contains(&n))) {
                rows.push(json!([case, rel, span]));
            }
        }
        Some(rows)
    }
}

pub fn index(
    data: &mut Data,
    files: &BTreeMap<String, File>,
    manifest: &str,
    body: &str,
) -> Result<()> {
    let Some(repo) = owner(manifest) else {
        return Ok(());
    };
    let mut rows = body.lines().enumerate().peekable();
    let mut count = 0;
    let mut budget = 256usize << 20;
    while let Some((i, header)) = rows.next() {
        if header.trim().is_empty() {
            continue;
        }
        let row = i + 1;
        let id = format!("{manifest}#{row}");
        if count >= 4096 {
            return Err("case_limit".into());
        }
        count += 1;
        let Some((path, _)) = header
            .strip_prefix("attack ")
            .and_then(|s| s.split_once(": "))
        else {
            data.fault(manifest, "header", &id);
            return Ok(());
        };
        if path.len() > 384 {
            return Err("case_limit".into());
        }
        let target = format!("{repo}/{path}");
        let mut old = Vec::new();
        let mut new = Vec::new();
        let mut last = row;
        while let Some((j, text)) = rows.next_if(|(_, s)| !s.starts_with("attack ")) {
            if text.trim().is_empty() {
                continue;
            }
            last = j + 1;
            let (sign, value) = text.split_once(' ').unwrap_or((text, ""));
            match sign {
                "-" => old.push(value),
                "+" => new.push(value),
                _ => {
                    data.fault(&id, "case_line", &last.to_string());
                    return Ok(());
                }
            }
        }
        data.nodes.insert(id.clone());
        data.link(manifest, "case", &id);
        data.defs
            .entry(id.clone())
            .or_default()
            .insert((manifest.to_owned(), row, last));
        let Some(file) = files.get(&target) else {
            data.fault(&id, "missing_target", &target);
            continue;
        };
        let needle = old.join("\n");
        if needle == new.join("\n") {
            data.fault(&id, "unchanged_target", &target);
        } else if needle.is_empty() {
            data.link(&id, "appends", &target);
        } else {
            budget = budget.checked_sub(file.bytes).ok_or("case_budget")?;
            let Some(at) = file.text.find(&needle) else {
                data.fault(&id, "stale_target", &target);
                continue;
            };
            let next = at + needle.chars().next().unwrap().len_utf8();
            let rel = if file.text[next..].contains(&needle) {
                "edits_first"
            } else {
                "edits"
            };
            let line = 1 + file.text[..at].bytes().filter(|&b| b == b'\n').count();
            data.link(&id, rel, &target);
            data.defs.entry(id).or_default().insert((
                target,
                line,
                line + needle.lines().count() - 1,
            ));
        }
    }
    if count == 0 {
        data.fault(manifest, "empty", "case");
    }
    Ok(())
}
