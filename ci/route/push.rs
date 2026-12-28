use crate::span;
use serde_json::{Value, json};
use std::{path::Path, process::Command};

fn parse(log: &str, base: &str, head: &str) -> Option<Value> {
    let mut rows = Vec::new();
    for line in log.lines().take(span::MAX + 1) {
        let mut parents = line.split(' ');
        let at = parents.next()?;
        if at == base {
            let edges = Value::Array(rows);
            let seal = span::select(&json!([base, head]), &edges)?;
            return Some(json!([edges, seal]));
        }
        let parent = parents.next()?;
        if parents.next().is_some() {
            return None;
        }
        rows.push(json!([at, parent]));
    }
    None
}

pub(crate) fn capture(root: &Path, base: &str, head: &str) -> Option<Value> {
    if !span::revision(base) || !span::revision(head) || base == head {
        return None;
    }
    let result = Command::new("git")
        .current_dir(root)
        .env_remove("GH_TOKEN")
        .env_remove("GITHUB_TOKEN")
        .args([
            "--no-replace-objects",
            "rev-list",
            "--parents",
            "--first-parent",
        ])
        .arg(format!("--max-count={}", span::MAX + 1))
        .args(["HEAD", "--"])
        .output()
        .ok()?;
    if !result.status.success() || result.stdout.len() > 16384 {
        return None;
    }
    parse(std::str::from_utf8(&result.stdout).ok()?, base, head)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn push_requires_a_present_base_and_exact_tip() {
        let [a, b, c, d] = ["1", "2", "3", "4"].map(|s| s.repeat(40));
        let good = format!("{a} {b}\n{b} {c}\n{c}\n");
        assert_eq!(parse(&good, &b, &a).unwrap()[1][4], 1);
        assert_eq!(parse(&good, &c, &a).unwrap()[1][4], 2);
        assert!(parse(&good, &b, &d).is_none());
        assert!(parse(&good, &d, &a).is_none());
        assert!(parse(&good, &a, &a).is_none());
        for bad in [
            format!("{a} {b}\n{b} {c}\n"),
            format!("{a} {b}\n{d} {c}\n{c}\n"),
            format!("{a} {b} {d}\n{b} {c}\n{c}\n"),
            format!("{a} {b}\n{b} {c} {d}\n{c}\n"),
            format!("{a} {b}\n{b} {a}\n{c}\n"),
        ] {
            assert!(parse(&bad, &c, &a).is_none());
        }
    }
}
