use super::{Channel, file};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{collections::BTreeSet, fs, path::Path};

pub(super) fn num(v: &Value) -> u64 {
    v.as_u64().unwrap()
}
pub(super) fn array(v: &Value, n: usize) -> &[Value] {
    let arr = v.as_array().unwrap();
    assert_eq!(arr.len(), n);
    arr
}
pub(super) fn med<const N: usize>(mut xs: [u64; N]) -> u64 {
    xs.sort_unstable();
    assert!(N % 2 == 1 && xs[0] > 0);
    xs[N / 2]
}
pub(super) fn run(c: &mut Channel, dir: &str) -> Value {
    let path = Path::new(dir);
    let bytes = fs::read(path.join("9.json")).unwrap();
    let schema = file("perf/protocol.json");
    let gate = c.call(&json!([19, file("ci/4.json")]))[1].clone();
    let (scores, plans) = verify(c, &bytes, &schema, &gate);
    json!([
        "native1",
        scores.iter().all(|v| v[5] == true),
        hex::encode(Sha256::digest(bytes)),
        scores,
        plans
    ])
}

pub(super) fn verify(
    c: &mut Channel,
    bytes: &[u8],
    schema: &Value,
    gate: &Value,
) -> (Vec<Value>, Vec<Value>) {
    let data: Value = serde_json::from_slice(bytes).unwrap();
    let m = &schema["method"];
    assert_eq!(schema["native"][0], 6);
    for list in [
        &schema["native_witness"],
        &m["n"],
        &m["work"],
        &m["streams"],
    ] {
        array(list, 6);
    }
    assert_eq!(data[1][4][3], data[1][5][3]);
    assert_ne!(data[1][4][5][2], data[1][5][5][2]);
    let mut scores = vec![];
    let mut plans = vec![];
    let mut seen = BTreeSet::new();
    assert_eq!(array(&data, 3)[0], 6);
    assert_eq!(data[2], schema["native_inputs"]);
    assert_eq!(
        array(&data[2], 6)
            .iter()
            .map(|v| v.as_str().unwrap())
            .collect::<BTreeSet<_>>()
            .len(),
        6
    );
    assert_ne!(m["training_seed"], m["holdout_seed"]);
    for (k, r) in array(&data[1], 6).iter().enumerate() {
        array(r, 10);
        assert_eq!(r[0], k);
        assert_eq!(r[1], m["n"][k]);
        assert_eq!(r[2], m["holdout_seed"]);
        let spec = file(&format!("streams/{}.json", m["streams"][k]));
        let reference = c.call(&json!([39, spec]));
        assert_eq!(reference[0], 39);
        let p = array(&r[4], 3);
        let tr = array(&r[5], 6);
        assert_eq!(&p[..2], &array(&reference, 4)[1..3]);
        assert_eq!(tr[0], 0);
        assert_eq!(tr[1], num(&r[1]) * 3 / 4);
        assert_eq!(tr[4], json!([]));
        assert!(array(&tr[5], 2).iter().all(|q| num(q) > 0));
        let ids = reference[3][3].as_array().unwrap();
        let best = array(&tr[3], ids.len())
            .iter()
            .zip(ids)
            .map(|(v, id)| {
                array(v, 4);
                assert_eq!(v[0], *id);
                let (ns, mem) = (num(&v[3]), num(&v[1]));
                assert!(mem > 0 && ns > 0);
                let times: [u64; 5] = serde_json::from_value(v[2].clone()).unwrap();
                assert!(!times.contains(&0));
                assert_eq!(med(times), ns);
                (u128::from(ns) * u128::from(mem), ns, mem, num(id))
            })
            .min()
            .unwrap();
        assert_eq!(p[2], best.3);
        assert_eq!(
            c.call(&json!([50, spec, p[2]])),
            json!([50, p[0], p[2], r[9]])
        );
        assert_eq!(
            c.call(&json!([40, p[0], p[1], p[2], [[2, 1, 0, 10]]]))[2][0],
            1
        );
        plans.push(r[4].clone());
        let samples: [[[u64; 7]; 5]; 3] = serde_json::from_value(r[7].clone()).unwrap();
        let heaps: [[u64; 7]; 3] = serde_json::from_value(r[8].clone()).unwrap();
        let hash = samples[0][0][3];
        assert_eq!(json!([r[3], tr[2], hash]), schema["native_witness"][k]);
        for (i, (s, h)) in samples.iter().zip(&heaps).enumerate() {
            assert!(h[5] >= h[1] && h[1] > 0 && s.iter().all(|v| v[1] == 0 && v[5] == 0));
            assert!(s.iter().chain([h]).all(|v| v[0] > 0
                && v[2] > 0
                && v[3] == hash
                && v[6] == h[6]
                && (v[6] > 0) == (i > 0)));
        }
        assert_eq!(heaps[1][6], heaps[2][6]);
        let points = [
            samples.map(|s| med(s.map(|v| v[0]))),
            samples.map(|s| med(s.map(|v| v[0] + v[4]))),
            heaps.map(|v| v[1]),
            heaps.map(|v| v[5]),
            samples.map(|s| med(s.map(|v| v[2]))),
        ];
        for (j, view) in array(&r[6], 2).iter().enumerate() {
            for (i, row) in array(view, 5).iter().enumerate() {
                let (a, b) = (points[i][0], points[i][j + 1]);
                assert!(a > 0 && b > 0);
                assert_eq!(array(row, 4)[0], a);
                assert_eq!(row[1], b);
                let ratio = a as f64 / b as f64;
                assert!((row[2].as_f64().unwrap() - ratio).abs() <= 2.0 * f64::EPSILON * ratio);
                let ok = a / b >= 1000;
                assert_eq!(row[3], ok);
                let result = c.call(&json!([34, gate, [a, b, 1000], []]));
                assert_eq!(result[3], json!([1, [[5, ok]]]));
                let work = num(&m["work"][k][j]);
                assert!(seen.insert((work, i)));
                scores.push(json!([work, i, a, b, 1000, ok, result]));
            }
        }
    }
    assert_eq!(scores.len(), 60);
    (scores, plans)
}
