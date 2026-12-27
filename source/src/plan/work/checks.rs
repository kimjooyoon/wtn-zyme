use crate::{Graph, Value, json};
use std::collections::{BTreeMap, BTreeSet, HashMap};

const MAX_CHECKS: usize = 512;
const CONTEXT: [&str; 5] = [
    "wtn-zyme/tests/context.rs",
    "wtn-zyme/tests/capabilities.rs",
    "wtn-zyme/tests/program_image.rs",
    "wtn-zyme/tests/discovery.rs",
    "wtn-zyme/tests/contract.rs",
];

fn is_context(key: &str) -> bool {
    key == "wtn-zyme/src/agent/context.rs" || key.starts_with("wtn-zyme/src/agent/context/")
}

fn test_path(key: &str) -> Option<&str> {
    key.split_once('/')?
        .1
        .strip_prefix("tests/")
        .filter(|s| !s.is_empty())
}

type Links<'a> = HashMap<&'a str, Vec<&'a str>>;
type Masks<'a> = HashMap<&'a str, u64>;

fn propagate<'a>(parents: &Links<'a>, mut seen: Masks<'a>) -> Masks<'a> {
    let mut wave = seen.clone();
    let mut next = Masks::new();
    while !wave.is_empty() {
        for (node, changed) in wave.drain() {
            let Some(owners) = parents.get(node) else {
                continue;
            };
            for &owner in owners {
                let inputs = seen.entry(owner).or_default();
                let added = changed & !*inputs;
                if added != 0 {
                    *inputs |= added;
                    *next.entry(owner).or_default() |= added;
                }
            }
        }
        std::mem::swap(&mut wave, &mut next);
    }
    seen
}

pub(super) fn affected(g: &Graph, paths: &[Value]) -> Option<Vec<Value>> {
    select(g, paths, false)
}

pub(super) fn compact(g: &Graph, paths: &[Value]) -> Option<Vec<Value>> {
    select(g, paths, true)
}

fn select(g: &Graph, paths: &[Value], masks: bool) -> Option<Vec<Value>> {
    if !(1..=64).contains(&paths.len()) {
        return None;
    }
    let keys = paths
        .iter()
        .map(Value::as_str)
        .collect::<Option<BTreeSet<_>>>()?;
    let keys: Vec<_> = keys.into_iter().collect();
    let mut rows = Vec::new();
    if masks {
        let digest = crate::hash(&serde_json::to_vec(&keys).ok()?);
        rows.push(json!(["mask", keys.len(), digest, "sorted_unique_lsb0"]));
    }
    let files = &g.data.files;
    let mut seeds = Masks::new();
    let mut context = 0_u64;
    for (i, &key) in keys.iter().enumerate() {
        if files.contains(key) {
            let bit = 1_u64 << i;
            seeds.insert(key, bit);
            if is_context(key) {
                context |= bit;
            }
        }
    }
    if seeds.is_empty() {
        rows.extend(
            keys.into_iter()
                .map(|key| json!(["hold", key, "unknown_path"])),
        );
        return Some(rows);
    }
    let mut parents = Links::new();
    let mut suites = Links::new();
    for (owner, rel, path) in &g.data.edges {
        parents.entry(path).or_default().push(owner);
        if matches!(rel.as_str(), "mod" | "path" | "include")
            && test_path(owner).is_some()
            && test_path(path).is_some()
            && files.contains(owner)
        {
            suites.entry(path).or_default().push(owner);
        }
    }
    let reached = propagate(&parents, seeds);
    let mut tests = Masks::new();
    let mut missing = 0_u64;
    for (&file, &mask) in &reached {
        if test_path(file).is_some() && file.ends_with(".rs") && files.contains(file) {
            tests.insert(file, mask);
        }
    }
    for (owner, rel, path) in &g.data.edges {
        if (rel == "test" || (rel == "checked_by" && test_path(path).is_some()))
            && let Some(&mask) = reached.get(owner.as_str())
        {
            if files.contains(path) {
                *tests.entry(path).or_default() |= mask;
            } else {
                missing |= mask;
            }
        }
    }
    let mut checks = BTreeMap::<&str, u64>::new();
    if context != 0 {
        for root in CONTEXT {
            if files.contains(root) {
                checks.insert(root, context);
            } else {
                missing |= context;
            }
        }
    }
    let candidates = propagate(&suites, tests);
    let mut overflow = 0_u64;
    for path in files {
        let key = path.as_str();
        if let Some(&mask) = candidates.get(key)
            && !suites.contains_key(key)
        {
            if checks.len() >= MAX_CHECKS && !checks.contains_key(key) {
                overflow |= mask;
            } else {
                *checks.entry(key).or_default() |= mask;
            }
        }
    }
    let mut covered = 0_u64;
    for (path, mask) in checks {
        covered |= mask;
        if masks {
            rows.push(json!([path, format!("{mask:016x}")]));
            continue;
        }
        let touched: Vec<_> = keys
            .iter()
            .enumerate()
            .filter_map(|(i, &key)| (mask & (1_u64 << i) != 0).then_some(key))
            .collect();
        rows.push(json!([path, touched]));
    }
    for (i, &key) in keys.iter().enumerate() {
        let bit = 1_u64 << i;
        let reason = if !files.contains(key) {
            "unknown_path"
        } else if overflow & bit != 0 {
            "check_limit"
        } else if missing & bit != 0 {
            "missing_test"
        } else if covered & bit == 0 {
            "no_test"
        } else {
            continue;
        };
        rows.push(json!(["hold", key, reason]));
    }
    Some(rows)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn snapshot(files: &[&str]) -> Graph {
        let mut g = Graph::default();
        g.data.files.extend(files.iter().map(|s| s.to_string()));
        g
    }

    #[test]
    fn shared_checks_keep_exact_transitive_inputs() {
        let a = "lines/src/state.rs";
        let b = "wtn/src/buy.rs";
        let first = "lines/tests/state.rs";
        let both = "wtn/tests/purchase.rs";
        let nested = "wtn/tests/purchase/receipt.rs";
        let mut g = snapshot(&[a, b, first, both, nested]);
        g.data.link("lines#state", "src", a);
        g.data.link("lines#state", "test", first);
        g.data.link("wtn#buy", "uses", "lines#state");
        g.data.link("wtn#buy", "checked_by", b);
        g.data.link("wtn#buy", "requires", "wtn#cycle");
        g.data.link("wtn#cycle", "requires", "wtn#buy");
        g.data.link("wtn#cycle", "checked_by", nested);
        g.data.link("wtn#buy", "test", both);
        g.data.link(both, "include", nested);
        let want = vec![json!([first, [a]]), json!([both, [a, b]])];
        for inputs in [[b, a, b], [a, b, a]] {
            assert_eq!(affected(&g, &inputs.map(Value::from)).unwrap(), want);
        }
        assert_eq!(
            affected(&g, &[json!(nested)]).unwrap(),
            [json!([both, [nested]])]
        );
        for (input, expected) in [(a, vec![first, both]), (b, vec![both])] {
            let edges = g.impact(&BTreeSet::from([input.to_owned()]));
            let direct: BTreeSet<_> = edges
                .iter()
                .filter(|(_, r, _)| r == "test")
                .map(|(_, _, t)| t.as_str())
                .collect();
            assert_eq!(direct, expected.into_iter().collect());
        }
    }

    #[test]
    fn stale_and_uncovered_paths_hold_without_hiding_known_checks() {
        let stale = "wtn-zyme/src/agent/context/gone.rs";
        let empty = "wtn-zyme/src/agent/contextual.rs";
        let key = "wtn-zyme/src/ops.rs";
        let test = "wtn-zyme/tests/known.rs";
        let mut g = snapshot(&[empty, key, test]);
        g.changed.insert(stale.into());
        g.data.link("z#ops", "src", key);
        g.data.link("z#ops", "test", test);
        g.data
            .link("z#ops", "checked_by", "wtn-zyme/tests/missing.rs");
        g.data.link("z#other", "checked_by", empty);
        let rows = affected(&g, &[stale, empty, key, stale].map(Value::from)).unwrap();
        assert_eq!(
            rows,
            [
                json!([test, [key]]),
                json!(["hold", stale, "unknown_path"]),
                json!(["hold", empty, "no_test"]),
                json!(["hold", key, "missing_test"])
            ]
        );
    }

    #[test]
    fn context_regression_suites_survive_missing_edges() {
        let files = [
            "wtn-zyme/src/agent/context.rs",
            "wtn-zyme/src/agent/context/tasks/bundle/stream.rs",
        ];
        let mut g = snapshot(&CONTEXT);
        g.data.files.extend(files.map(str::to_owned));
        let paths = files.map(Value::from);
        let rows = affected(&g, &paths).unwrap();
        assert_eq!(rows.len(), 5);
        for root in CONTEXT {
            assert!(rows.contains(&json!([root, files])));
        }
        g.data.files.remove(CONTEXT[0]);
        let partial = affected(&g, &paths).unwrap();
        assert_eq!(partial.len(), 6);
        for key in files {
            assert!(partial.contains(&json!(["hold", key, "missing_test"])));
        }
    }

    #[test]
    fn input_and_fanout_limits_are_explicit() {
        let mut g = Graph::default();
        let inputs: Vec<_> = (0..64).map(|i| format!("z/src/{i:02}.rs")).collect();
        for k in &inputs {
            g.data.files.insert(k.clone());
            g.data.link("z#all", "src", k);
        }
        let paths: Vec<_> = inputs.iter().map(|k| json!(k)).collect();
        assert!(affected(&g, &[]).is_none());
        assert!(affected(&g, &[Value::Null]).is_none());
        assert!(affected(&g, &vec![json!("x"); 65]).is_none());
        for i in 0..=MAX_CHECKS {
            let path = format!("z/tests/t{i:03}.rs");
            g.data.link("z#all", "test", &path);
            g.data.files.insert(path);
        }
        let rows = affected(&g, &paths).unwrap();
        let packed = compact(&g, &paths).unwrap();
        assert_eq!(&packed[MAX_CHECKS + 1..], &rows[MAX_CHECKS..]);
        assert_eq!(rows.len(), MAX_CHECKS + 64);
        assert_eq!(rows[0], json!(["z/tests/t000.rs", inputs]));
        assert_eq!(
            rows.last(),
            Some(&json!(["hold", inputs[63], "check_limit"]))
        );
    }

    #[test]
    fn compact_rebuilds_every_bit_and_shared_suite() {
        let mut g = Graph::default();
        let keys: Vec<_> = (0..64).map(|i| format!("z/src/{i:02}.rs")).collect();
        let all = "z/tests/all.rs";
        g.data.files.insert(all.into());
        for (i, key) in keys.iter().enumerate() {
            let test = format!("z/tests/one{i:02}.rs");
            g.data.files.insert(key.clone());
            g.data.files.insert(test.clone());
            g.data.link(key, "test", &test);
            g.data.link(key, "checked_by", all);
        }
        let paths: Vec<_> = keys.iter().rev().map(|key| json!(key)).collect();
        let plain = affected(&g, &paths).unwrap();
        let packed = compact(&g, &paths).unwrap();
        let digest = crate::hash(&serde_json::to_vec(&keys).unwrap());
        assert_eq!(packed[0], json!(["mask", 64, digest, "sorted_unique_lsb0"]));
        assert_eq!(packed[1], json!([all, "ffffffffffffffff"]));
        assert_eq!(packed.len(), 66);
        let mut rebuilt = Vec::new();
        for (i, row) in packed[1..].iter().enumerate() {
            let hex = row[1].as_str().unwrap();
            assert_eq!(hex.len(), 16);
            let mask = u64::from_str_radix(hex, 16).unwrap();
            if i > 0 {
                assert_eq!(mask, 1_u64 << (i - 1));
            }
            let touched: Vec<_> = (0..64)
                .filter(|&bit| mask & (1_u64 << bit) != 0)
                .map(|bit| &keys[bit])
                .collect();
            rebuilt.push(json!([row[0], touched]));
        }
        assert_eq!(rebuilt, plain);
    }

    #[test]
    fn compact_keeps_uncovered_positions_and_unknown_holds() {
        let unknown = "z/src/a.rs";
        let idle = "z/src/b.rs";
        let source = "z/src/c.rs";
        let test = "z/tests/covered.rs";
        let mut g = snapshot(&[idle, source, test]);
        g.data.link(source, "test", test);
        g.data.link(source, "test", "z/tests/missing.rs");
        let paths = [source, unknown, idle, source].map(Value::from);
        let packed = compact(&g, &paths).unwrap();
        let sorted = [unknown, idle, source].map(Value::from);
        assert_eq!(compact(&g, &sorted).unwrap(), packed);
        assert_eq!(packed[0][1], 3);
        assert_eq!(packed[1], json!([test, "0000000000000004"]));
        assert_eq!(&packed[2..], &affected(&g, &paths).unwrap()[1..]);
        let only = [json!(unknown), json!(unknown)];
        let held = compact(&g, &only).unwrap();
        assert_eq!(held[0][1], 1);
        assert_eq!(&held[1..], affected(&g, &only).unwrap());
    }
}
