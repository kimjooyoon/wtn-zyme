use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::env;
use std::fmt::Write;
use wtn_zyme::{Agent, flow::Flow};

mod engine {
    include!(env!("COMPARATOR"));

    pub fn run(reference: &[u64], chunks: &[&[u64]]) -> Option<Mismatch> {
        let mut c = Compare::new(reference);
        let mut actual = vec![];
        for &chunk in chunks {
            let before = c.offset;
            actual.extend_from_slice(chunk);
            c.push(chunk);
            assert!(c.offset <= reference.len());
            let d = difference(reference, &actual);
            if d.as_ref().is_none_or(|d| d.2.is_none()) {
                assert_eq!((c.offset, &c.first), (actual.len(), &None));
            } else {
                assert_eq!((c.offset, &c.first), (before, &d));
            }
        }
        let result = c.finish();
        assert_eq!(result, difference(reference, &actual));
        result
    }

    fn difference(a: &[u64], b: &[u64]) -> Option<Mismatch> {
        let i = (0..a.len().max(b.len())).find(|&i| a.get(i) != b.get(i))?;
        Some(Mismatch(i, a.get(i).copied(), b.get(i).copied()))
    }
}

fn words(n: u32) -> Vec<u64> {
    (0..n.ilog2())
        .map(|i| if (n >> i) & 1 == 0 { 0 } else { u64::MAX })
        .collect()
}

fn partitions() -> usize {
    let mut count = 0;
    for e in (1..64).map(words) {
        for a in (1..64).map(words) {
            for mask in 0..1usize << a.len().saturating_sub(1) {
                let mut chunks = vec![&a[..0]];
                let mut begin = 0;
                for i in 1..a.len() {
                    if mask & (1 << (i - 1)) != 0 {
                        chunks.extend([&a[begin..i], &a[..0]]);
                        begin = i;
                    }
                }
                chunks.extend([&a[begin..], &a[..0]]);
                engine::run(&e, &chunks);
                count += 1;
            }
        }
    }
    count
}

fn lean_case(out: &mut String, e: &[u64], cs: &[&[u64]]) {
    let val = |v: Option<u64>| v.map_or_else(|| "none".into(), |n| format!("some {n}"));
    let result = engine::run(e, cs).map_or_else(
        || "none".into(),
        |d| format!("some ⟨{}, {}, {}⟩", d.0, val(d.1), val(d.2)),
    );
    writeln!(out, "    Comparison.compare {e:?} {cs:?} = {result} ∧").unwrap();
}

fn observation(out: &Value) -> Vec<Vec<u64>> {
    let decode = |v: &Value| serde_json::from_value::<Vec<u64>>(v.clone()).unwrap();
    let mut cs = vec![];
    assert_eq!(out[0], 41);
    for log in out[5].as_array().unwrap() {
        cs.push(vec![log[0].as_u64().unwrap()]);
        if !log[1].is_null() {
            cs.push(decode(&log[1]));
        }
        cs.push(decode(&log[2]));
    }
    cs.push(vec![out[3].as_u64().unwrap(), out[4].as_u64().unwrap()]);
    cs.push(decode(&out[1]));
    cs.push(decode(&out[2]));
    cs
}

fn main() {
    let mut live = String::from("import Comparison\nnamespace Comparison\ntheorem recorded :\n");
    for e in [
        vec![],
        vec![0],
        vec![0, u64::MAX],
        vec![0, 0, 2],
        vec![0, u64::MAX, 2, 3],
    ] {
        lean_case(&mut live, &e, &[&[], &[0, u64::MAX], &[], &[2], &[]]);
    }
    let mut agent = Agent::open(None).unwrap();
    let mut cases = vec![];
    let mut probes = 0;
    let mut accepted = 0;
    for src in [
        include_str!("../../../streams/5.json"),
        include_str!("../../../streams/2.json"),
        include_str!("../../../streams/3.json"),
    ] {
        let mut spec: Value = serde_json::from_str(src).unwrap();
        let rows = if spec[1] == 4 {
            json!([
                [2, 1, 0, 1000],
                [7, 1, 2, 100],
                [7, 1, 1, 100],
                [0, 2, 0, 0]
            ])
        } else {
            json!([[1, 2], [3, 0], [7, 1]])
        };
        for view in 0..4 {
            if spec[3] == 0 && view % 2 == 1 {
                continue;
            }
            spec[4] = json!(view);
            let f = Flow::compile(&spec).unwrap();
            let tuned = agent.request(&json!([43, spec, rows, 2])).unwrap();
            let base = agent
                .request(&json!([40, tuned[1], tuned[2], 0, rows]))
                .unwrap();
            let ref_chunks = observation(&base);
            let reference = ref_chunks.concat();
            let digest = Sha256::digest(
                reference
                    .iter()
                    .flat_map(|n| n.to_le_bytes())
                    .collect::<Vec<_>>(),
            );
            let hex: String = digest.iter().map(|x| format!("{x:02x}")).collect();
            assert_eq!(tuned[4][2], hex);
            assert_eq!(tuned[4][4], json!([]));
            let ids: Vec<u8> = tuned[4][3]
                .as_array()
                .unwrap()
                .iter()
                .map(|v| v[0].as_u64().unwrap().try_into().unwrap())
                .collect();
            assert_eq!(ids, f.strategies());
            assert!(ids.iter().any(|&id| tuned[3] == id));
            assert_eq!(tuned[3], tuned[5][6]);
            assert_eq!(observation(&tuned[5]), ref_chunks);
            for &id in &ids {
                let actual = agent
                    .request(&json!([40, tuned[1], tuned[2], id, rows]))
                    .unwrap();
                let chunks = observation(&actual);
                assert_eq!(ref_chunks, chunks);
                let chunks: Vec<&[u64]> = chunks.iter().map(Vec::as_slice).collect();
                assert_eq!(engine::run(&reference, &chunks), None);
                accepted += 1;
            }
            let cs: Vec<&[u64]> = ref_chunks.iter().map(Vec::as_slice).collect();
            let mut changed = reference.clone();
            for i in 0..reference.len() {
                changed[i] ^= 1 << 63;
                assert_eq!(engine::run(&changed, &cs).unwrap().0, i);
                changed[i] = reference[i];
                assert_eq!(engine::run(&changed[..i], &cs).unwrap().0, i);
                probes += 2;
            }
            changed.push(u64::MAX);
            assert_eq!(engine::run(&changed, &cs).unwrap().0, reference.len());
            probes += 1;
            if view == 2 {
                lean_case(&mut live, &reference, &cs);
                lean_case(&mut live, &changed, &cs);
                lean_case(&mut live, &reference[..1], &cs);
            }
            cases.push(json!([spec[3], view, ids, cs, reference.len()]));
        }
    }
    live.push_str("    True := by decide +kernel\nrun_cmd audit [``recorded]\nend Comparison\n");
    if env::args().nth(2).as_deref() == Some("1") {
        std::fs::write(env::var_os("COMPARE_CASES").unwrap(), live).unwrap();
    }
    let mut report = json!({"rust":{"partitions":partitions(),"profiles":cases.len(),"strategies":accepted,"rejected":probes}});
    let selected = env::args().nth(1).unwrap_or_default();
    if !selected.is_empty() {
        report["selected"] = cases[selected.parse::<usize>().unwrap()].clone()
    }
    println!("{report}");
}
