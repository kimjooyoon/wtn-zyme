use crate::{Result, Value, json};
use std::{collections::BTreeSet, fmt::Write};

const ROOT: &str = "wtn-zyme";
const LIMIT: u64 = 400;

fn name(s: &str) -> bool {
    s.as_bytes().first().is_some_and(u8::is_ascii_lowercase)
        && s.bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

fn hex(s: &str, width: usize) -> bool {
    s.len() == width
        && s.bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

fn parse(pins: &Value) -> Result<Vec<[&str; 3]>> {
    let rows = pins
        .as_array()
        .filter(|rows| (1..=16).contains(&rows.len()))
        .ok_or("source_pins")?;
    let mut seen = BTreeSet::from([ROOT]);
    let mut parsed = Vec::with_capacity(rows.len());
    for row in rows {
        let Some([slug, repo, rev]) = row.as_array().map(Vec::as_slice) else {
            return Err("source_row".into());
        };
        let slug = slug.as_str().ok_or("source_slug")?;
        let rev = rev.as_str().ok_or("source_rev")?;
        let origin = if slug == "wtn-scale" { "wtn" } else { slug };
        if !name(slug) || repo.as_str() != Some(origin) || !hex(rev, 40) || !seen.insert(slug) {
            return Err("source_pin".into());
        }
        parsed.push([slug, origin, rev]);
    }
    Ok(parsed)
}

pub(super) fn wtn(pins: &Value) -> Result<&str> {
    parse(pins)?
        .into_iter()
        .find(|row| row[0] == "wtn")
        .map(|row| row[2])
        .ok_or_else(|| "wtn_pin".into())
}

pub(super) fn list(pins: &Value) -> Result<String> {
    let mut out = String::new();
    for [slug, repo, rev] in parse(pins)? {
        writeln!(out, "{slug}\t{repo}\t{rev}")?;
    }
    Ok(out)
}

fn matches_ref(row: &Value, expected: &str) -> bool {
    let Some([rev, files, long, max]) = row.as_array().map(Vec::as_slice) else {
        return false;
    };
    let (Some(files), Some(long), Some(max)) = (files.as_u64(), long.as_u64(), max.as_u64()) else {
        return false;
    };
    rev.as_str() == Some(expected)
        && long <= files
        && (files != 0 || max == 0)
        && (long > 0) == (max > LIMIT)
}

pub(super) fn check(pins: &Value, graph: &Value, head: &str) -> Result<Value> {
    let pins = parse(pins)?;
    let repo = &graph["repo"];
    if graph["ok"] != true
        || graph["v"] != 1
        || graph["limit"] != LIMIT
        || !graph["hold"].as_array().is_some_and(Vec::is_empty)
        || !graph["epoch"].as_str().is_some_and(|s| hex(s, 64))
    {
        return Err("source_graph".into());
    }
    if !hex(head, 40)
        || repo.as_object().ok_or("source_repo")?.len() != pins.len() + 1
        || !matches_ref(&repo[ROOT], head)
        || pins
            .into_iter()
            .any(|[slug, _, rev]| !matches_ref(&repo[slug], rev))
    {
        return Err("source_refs".into());
    }
    let count = |key: &str| graph[key].as_array().map(Vec::len).ok_or("source_rows");
    Ok(json!([
        graph["epoch"],
        repo,
        count("edges")?,
        graph["copies"].as_object().ok_or("source_copies")?.len(),
        count("review")?,
        count("unresolved")?
    ]))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture() -> (Value, Value, String) {
        let pins: Value = serde_json::from_str(include_str!("../../../ci/source.json")).unwrap();
        let head = "a".repeat(40);
        let mut g = crate::Graph {
            epoch: "b".repeat(64),
            ..Default::default()
        };
        g.repos.insert(ROOT.into(), head.clone());
        for row in pins.as_array().unwrap() {
            g.repos.insert(
                row[0].as_str().unwrap().into(),
                row[2].as_str().unwrap().into(),
            );
        }
        g.changed.insert("a".into());
        for (from, to) in [("b", "a"), ("c", "b"), ("d", "e")] {
            g.data.edges.insert((from.into(), "src".into(), to.into()));
        }
        g.data.dupes.insert("same".into(), Default::default());
        (pins, g.report(), head)
    }

    #[test]
    fn included_peers_keep_order_and_separate_historical_refs() {
        let (pins, graph, head) = fixture();
        let text = list(&pins).unwrap();
        assert!(text.ends_with('\n'));
        let rows: Vec<_> = text
            .lines()
            .map(|line| line.split('\t').collect::<Vec<_>>())
            .collect();
        assert_eq!(json!(rows), pins);
        assert!(text.contains("wtn-scale\twtn\t"));
        assert_eq!(
            check(&pins, &graph, &head).unwrap(),
            json!([graph["epoch"], graph["repo"], 3, 1, 2, 0])
        );
        for (left, right) in [("wtn", "wtn-scale"), ("needs", "deals"), ("formal", ROOT)] {
            let mut swapped = graph.clone();
            swapped["repo"][left] = graph["repo"][right].clone();
            swapped["repo"][right] = graph["repo"][left].clone();
            assert!(check(&pins, &swapped, &head).is_err());
        }
    }

    #[test]
    fn pin_bounds_and_origin_are_checked_before_emitting_rows() {
        let mut rows = (0..17)
            .map(|i| {
                let slug = format!("r{i}");
                json!([slug, slug, format!("{i:040x}")])
            })
            .collect::<Vec<_>>();
        assert!(list(&json!(rows)).is_err());
        rows.pop();
        assert_eq!(list(&json!(rows)).unwrap().lines().count(), 16);
        let rev = "c".repeat(40);
        let first = json!(["a", "a", rev]);
        assert_eq!(list(&json!([first])).unwrap(), format!("a\ta\t{rev}\n"));
        for bad in [
            json!(null),
            json!([]),
            json!([first, first]),
            json!([[ROOT, ROOT, rev]]),
            json!([first, ["a", "a", "d".repeat(40)]]),
            json!([["a", "b", rev]]),
            json!([["wtn-scale", "wtn-scale", rev]]),
            json!([["a", "a", 0]]),
            json!([["1x", "1x", rev]]),
            json!([["x\n", "x\n", rev]]),
            json!([["a", "a", "C".repeat(40)]]),
            json!([["a", "a", "c".repeat(39)]]),
            json!([first, ["b", "b", rev, 0]]),
        ] {
            assert!(list(&bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn graph_requires_exact_membership_and_well_formed_summary() {
        let (pins, graph, head) = fixture();
        let mut substituted = pins.clone();
        substituted[0][1] = json!(ROOT);
        assert!(check(&substituted, &graph, &head).is_err());
        let mut other = graph.clone();
        other["repo"]["foreign"] = graph["repo"]["wtn"].clone();
        assert!(check(&pins, &other, &head).is_err());
        other["repo"].as_object_mut().unwrap().remove("wtn");
        assert!(check(&pins, &other, &head).is_err());
        assert!(check(&pins, &graph, &"d".repeat(40)).is_err());
        for (path, value) in [
            ("/ok", json!(1)),
            ("/v", json!(2)),
            ("/limit", json!(401)),
            ("/hold", json!([1])),
            ("/epoch", json!("bad")),
            ("/edges", json!({})),
            ("/copies", json!([])),
            ("/review", json!(0)),
            ("/unresolved", Value::Null),
            ("/repo/wtn-zyme", json!([head])),
            ("/repo/wtn/1", json!(-1)),
            ("/repo/lines/2", json!(1)),
        ] {
            let mut bad = graph.clone();
            *bad.pointer_mut(path).unwrap() = value;
            assert!(check(&pins, &bad, &head).is_err(), "{path}");
        }
    }
}
