use serde_json::{Value, json};
use std::sync::OnceLock;

type R<T> = Result<T, (u32, usize)>;
include!("extracted.rs");

type Pair = [u64; 2];

fn median(xs: &[u64]) -> u64 {
    let mut values = xs.to_vec();
    let middle = values.len() / 2;
    *values.select_nth_unstable(middle).1
}

fn wins(p: &Pair) -> bool {
    u128::from(p[1]) * 100 < u128::from(p[0]) * 97
}

fn durable(xs: &[Pair]) -> bool {
    !xs.is_empty()
        && (0..xs.len()).all(|skip| {
            let retained = xs
                .iter()
                .enumerate()
                .filter(|(i, p)| *i != skip && wins(p))
                .count();
            retained * 2 > xs.len() - 1
        })
}

fn oriented(seq: &Value) -> Vec<Pair> {
    list(seq)
        .unwrap()
        .iter()
        .enumerate()
        .map(|(i, row)| {
            let order = i % 2;
            assert_eq!(row[0], order);
            [
                positive(&row[1 + order]).unwrap(),
                positive(&row[2 - order]).unwrap(),
            ]
        })
        .collect()
}

fn pairs(xs: &[Pair]) -> String {
    let data = xs
        .iter()
        .map(|[x, y]| format!("⟨{x},{y}⟩"))
        .collect::<Vec<_>>();
    format!("[{}]", data.join(","))
}

pub(super) struct History {
    pub support: String,
    pub detail: Vec<Value>,
    pub resolved: bool,
    pub fragile: u64,
    pub counts: Vec<usize>,
}

impl History {
    pub fn new(m: &Value, clock: &Value, session: bool) -> Self {
        let mut detail = Vec::new();
        let resolved = resolved_peak(m, &mut detail).unwrap();
        if !session {
            assert!(!resolved && detail.is_empty() && m.get("samples").is_none());
            return Self {
                support: "historical".into(),
                detail: vec![json!(["median_only", 520, 521])],
                resolved,
                fragile: 0,
                counts: vec![],
            };
        }
        let ns = oriented(&m["samples"][0]);
        let mem = oriented(&m["samples"][1]);
        let idle: Vec<_> = oriented(&m["idle"]).into_iter().flatten().collect();
        let rss: Vec<_> = mem.iter().flatten().copied().collect();
        assert_eq!(rss.len(), idle.len());
        let floor = *rss.iter().min().unwrap();
        let ceiling = *idle.iter().max().unwrap();
        assert_eq!(resolved, rss.iter().all(|x| idle.iter().all(|y| x > y)));
        assert_eq!(
            detail,
            [json!(["launch_peak", 521, floor, ceiling, m["idle"]])]
        );
        let (history, flags) = trace(m, clock).unwrap();
        let mut expected = vec![json!(["pair", m["pair"], m["raw"]])];
        let mut counts = Vec::new();
        let mut fragile = 0;
        for (i, (xs, key)) in [(&ns, "ns"), (&mem, "rss")].into_iter().enumerate() {
            let mut mad = Vec::new();
            for side in 0..2 {
                let col = xs.iter().map(|p| p[side]).collect::<Vec<_>>();
                let center = median(&col);
                assert_eq!(m[key][side], center);
                mad.push(median(
                    &col.iter().map(|v| v.abs_diff(center)).collect::<Vec<_>>(),
                ));
            }
            let stable = durable(xs);
            let count = xs.iter().filter(|p| wins(p)).count();
            counts.push(count);
            if !stable {
                fragile |= 1 << i;
            }
            expected.push(json!(["mad", 520 + i, mad, count, xs.len(), 300, stable]));
        }
        for (i, xs) in [
            m["samples"][0].as_array().unwrap(),
            m["samples"][1].as_array().unwrap(),
        ]
        .into_iter()
        .enumerate()
        {
            expected.extend(xs.iter().enumerate().map(|(j, p)| json!([520 + i, j, p])));
        }
        assert_eq!(flags, fragile);
        assert_eq!(history, expected);
        expected.extend(detail);
        let support = format!("paired {} {} {rss:?} {idle:?}", pairs(&ns), pairs(&mem));
        Self {
            support,
            detail: expected,
            resolved,
            fragile,
            counts,
        }
    }
}

pub(super) fn work(a: &Value, b: &Value) -> usize {
    assert!(same_work(a, b));
    assert_ne!(a["pair"][1], b["pair"][1]);
    assert_eq!(a["size"][1], 16);
    assert_eq!(b["size"][1], 1);
    let mut rejected = 0;
    for path in [
        "/raw", "/pair/0", "/pair/2", "/pair/3", "/size/0", "/size/2", "/size/4",
    ] {
        let mut broken = b.clone();
        *broken.pointer_mut(path).unwrap() = Value::Null;
        assert!(!same_work(a, &broken));
        rejected += 1;
    }
    rejected
}

fn generated(bits: usize, len: usize) -> (Vec<Pair>, Value, Value) {
    let mut samples = Vec::new();
    let mut costs = Vec::new();
    for i in 0..len {
        let offered = if bits & (1 << i) == 0 { 97 } else { 96 };
        costs.push([100, offered]);
        samples.push(if i % 2 == 0 {
            json!([0, 100, offered])
        } else {
            json!([1, offered, 100])
        });
    }
    let center = median(&costs.iter().map(|p| p[1]).collect::<Vec<_>>());
    (costs, Value::Array(samples), json!([100, center]))
}

pub(super) fn controls(clock: &Value, seed: &Value, full: bool) -> Value {
    assert_eq!(
        [clock["runs"].clone(), clock["rss"].clone()],
        [json!(9), json!(3)]
    );
    let mut row = json!({"pair":seed["pair"],"raw":seed["raw"]});
    let mut tally = [0; 4];
    let mut pivot = Vec::new();
    let cases = if full {
        (0..4096).collect::<Vec<_>>()
    } else {
        vec![0, 31, 63, 255, 511, 512, 1023, 1536, 2047, 3072, 3583, 4095]
    };
    for n in cases {
        let (time, t, m) = generated(n & 511, 9);
        let (memory, r, w) = generated(n >> 9, 3);
        row["samples"] = json!([t, r]);
        row["ns"] = m;
        row["rss"] = w;
        let (rows, flags) = trace(&row, clock).unwrap();
        let expected = u64::from(!durable(&time)) + 2 * u64::from(!durable(&memory));
        assert_eq!(flags, expected);
        tally[flags as usize] += 1;
        if n == 31 || n == 63 {
            pivot.push(json!([row["ns"], rows[1][2], rows[1][3], rows[1][6]]));
        }
    }
    assert_eq!(
        json!(pivot),
        json!([[[100, 96], [0, 0], 5, false], [[100, 96], [0, 0], 6, true]])
    );
    let mut failures = 0;
    for (path, replacement) in [
        ("/samples/0/1/0", 0),
        ("/samples/0/0/1", 0),
        ("/rss/0", 101),
        ("/ns/0", u64::MAX),
    ] {
        let mut bad = row.clone();
        *bad.pointer_mut(path).unwrap() = json!(replacement);
        assert!(trace(&bad, clock).is_err());
        failures += 1;
    }
    for offset in [95, 96, 97] {
        row["idle"] = json!([[0, 90, 90], [1, 90, offset], [0, 90, 90]]);
        row["above_idle"] = json!(offset < 96);
        assert_eq!(resolved_peak(&row, &mut vec![]).unwrap(), offset < 96);
        row["above_idle"] = json!(offset >= 96);
        assert!(resolved_peak(&row, &mut vec![]).is_err());
        failures += 1;
    }
    json!({"votes":tally,"rejected":failures,"pivot":pivot})
}
