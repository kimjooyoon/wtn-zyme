use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{fs, path::PathBuf};
use wtn_zyme::{Agent, compile};

#[path = "ecosystem/fleet.rs"]
mod fleet;

fn open() -> Agent {
    Agent::open(None).unwrap()
}
fn ask(a: &mut Agent, q: Value) -> Value {
    a.request(&q).unwrap()
}
fn id(v: &Value) -> String {
    hex::encode(Sha256::digest(serde_json::to_vec(v).unwrap()))
}

#[test]
fn find_compose_export_replay() {
    let mut a = open();
    let match_set = ask(
        &mut a,
        json!([17, [1, 1], 1, 0, [[[4, 5], [], 9], [[2, 0], [], 2]]]),
    );
    let key = match_set[1][0][1].clone();
    assert_eq!(match_set[1].as_array().unwrap().len(), 1);
    assert_eq!(key, ask(&mut a, json!([18, 0]))[1]);
    let custom = json!([
        1,
        [1, 1],
        1,
        0,
        [key, 1],
        [[1, 3], [12, 1, 0, 2], [12, 0, 3, 1]],
        [[[7, 4], [], 25], [[10, 0], [], 30]]
    ]);
    let saved = ask(&mut a, json!([16, custom]));
    let mut pinned = custom;
    pinned[4][1] = ask(&mut a, json!([18, 1]))[1].clone();
    assert_eq!(saved[1], id(&pinned));
    assert_eq!(ask(&mut a, json!([16, pinned])), saved);
    let job = json!([
        1,
        0,
        [saved[1], 7],
        [
            [10, 0],
            [10, 1],
            [12, 0, 0, 1],
            [1, 10],
            [1, 50],
            [12, 1, 2, 3, 4],
            [48, 5]
        ]
    ]);
    let pkg = ask(&mut a, json!([20, job]));
    assert_eq!(pkg[1], id(&pkg[2]));
    assert_eq!(pkg[2][2].as_array().unwrap().len(), 6);
    let mut b = open();
    assert!(b.request(&json!([19, job])).is_err());
    let copied = ask(&mut b, json!([21, pkg[1], pkg[2]]));
    assert_eq!(copied[1], pkg[2][3]);
    assert_eq!(ask(&mut b, json!([20, job])), pkg);
    assert_eq!(ask(&mut b, json!([22, job])), json!([0, 1, [], 2]));
    assert_eq!(
        ask(&mut b, json!([9, 1, [[0, 1], [4, 6], [16, 2], [80, 3]]])),
        json!([9, 1, [[10], [18], [50], [50]]])
    );
    assert_eq!(
        ask(&mut b, json!([1, 1, [], [13, 5]])),
        json!([1, 2, [[0, 44]]])
    );
    assert_eq!(ask(&mut b, json!([7, 2]))[2][1], 0);
}

#[test]
fn portable_verification_is_all_or_nothing() {
    let mut a = open();
    let key = ask(
        &mut a,
        json!([16, [1, [1], 1, 0, [0], [[12, 0, 0, 0]], [[[21], [], 42]]]]),
    )[1]
    .clone();
    let pkg = ask(
        &mut a,
        json!([20, [1, 0, [key], [[10, 0], [12, 0, 0], [48, 1]]]]),
    );
    let mut b = open();
    for i in 0..5 {
        let mut data = pkg[2].clone();
        match i {
            0 => data[3][0] = json!(0),
            1 => data[2][1][1][6][0][2] = json!(99),
            2 => data[2].as_array_mut().unwrap().swap(0, 1),
            3 => data[1][1] = json!(1),
            _ => data[2].as_array_mut().unwrap().push(pkg[2][2][0].clone()),
        }
        assert!(b.request(&json!([21, pkg[1], data])).is_err());
        assert!(b.request(&json!([21, id(&data), data])).is_err());
        assert!(b.request(&json!([18, key])).is_err());
    }
}

#[test]
fn admission_rejects_unsound_definitions() {
    let mut a = open();
    for (def, code) in [
        (json!([1, [1], 1, 0, [], [[34, 0, 0]], [[[3], [], 8]]]), 30),
        (json!([1, [1], 1, 0, [], [[10, 0]], [[[1], [], 1]]]), 26),
        (
            json!([
                1,
                [1],
                1,
                0,
                [],
                [[3, [129, 48]], [51, 0, 1]],
                [[[1], [], 1]]
            ]),
            26,
        ),
        (
            json!([1, [2, 1], 1, 0, [], [[64, 0, 1]], [[["a", 1], [], 1]]]),
            26,
        ),
        (
            json!([1,[2],1,0,[11],[[12,0,0]],[[["a"],[{"who":"a","has":1}],1]]]),
            26,
        ),
        (json!([1, [2], 1, 0, [], [[32, 0, 0]], [[["a"], [], 1]]]), 3),
        (
            json!([1, [1], 1, 0, ["bad"], [[12, 0, 0]], [[[1], [], 1]]]),
            28,
        ),
        (json!([1, [1], 1, 0, [], [[1, 2]], [[[1], [], 2]]]), 29),
        (json!([1, [1], 1, 0, [], [[32, 1, 0]], [[[1], [], 1]]]), 27),
        (json!([1, [1], 1, 0, [], [[32, 0, 0]], []]), 27),
    ] {
        assert_eq!(a.request(&json!([16, def])).unwrap_err().0, code);
    }
    assert_eq!(
        ask(&mut a, json!([17, null, null, 1]))[1]
            .as_array()
            .unwrap()
            .len(),
        16
    );
}

#[test]
fn inferred_function_is_reusable() {
    let mut a = open();
    let cases = json!([[[3, 7], 13], [[8, 0], 16], [[4, 1], 9], [[0, 5], 5]]);
    assert_eq!(
        a.request(&json!([24, cases, [2], [32, 34], 1])),
        Err((32, 1))
    );
    let q = json!([24, cases, [2], [32, 34], 4096]);
    let r = ask(&mut a, q.clone());
    assert_eq!(ask(&mut a, q), r);
    assert!(a.request(&json!([18, r[3]])).is_err());
    assert_eq!(ask(&mut a, json!([16, r[2]]))[1], r[3]);
    let job = json!([1, 0, [r[3]], [[10, 0], [10, 1], [12, 0, 0, 1], [48, 2]]]);
    ask(&mut a, json!([22, job]));
    let rows: Vec<_> = (0..32).flat_map(|x| (0..32).map(move |y| [x, y])).collect();
    let out = ask(&mut a, json!([9, 1, rows]));
    for (j, [x, y]) in rows.into_iter().enumerate() {
        assert_eq!(out[2][j][0], 2 * x + y)
    }
    let bool_fn = ask(
        &mut a,
        json!([
            24,
            [[[1, 0], true], [[3, 3], true], [[0, 1], false]],
            [],
            [35, 40],
            128
        ]),
    );
    assert_eq!(bool_fn[2][2], 4);
}

#[test]
fn typed_frontier_and_binding() {
    let mut a = open();
    let p = ask(&mut a, json!([11, [1, 1, [13], [[2, "ann"], [10, 0]]]]));
    assert_eq!(p[1], json!([2, 1]));
    assert_eq!(p[2], json!([0, 1]));
    assert_eq!(p[3], json!([0]));
    assert_eq!(p[5], json!([0]));
    assert!(!p[4].as_array().unwrap().contains(&json!(64)));
    assert_eq!(p[6], false);
    let job = json!([1, 1, [13], [[2, "ann"], [10, 0], [12, 0, 0, 1], [54, 2]]]);
    assert_eq!(ask(&mut a, json!([11, job]))[6], true);
    assert_eq!(
        ask(&mut a, json!([22, job])),
        json!([0, 1, ["balance ann"], 1])
    );
    let answers = json!([{"who":"ann","has":3}]);
    assert_eq!(
        ask(&mut a, json!([1, 1, answers, [3]])),
        json!([1, 2, [[5, true]]])
    );
    assert_eq!(a.request(&json!([9, 2, [[3]]])), Err((26, 0)));
    let closed = ask(&mut a, json!([23, job, [4]]));
    let src: Vec<u8> = serde_json::from_value(closed[1].clone()).unwrap();
    let p = compile(&src).unwrap();
    assert_eq!(p.arity(), 0);
    assert_eq!(
        p.eval(answers.as_array().unwrap()).unwrap(),
        [json!([5, false])]
    );
}

#[test]
fn shared_dag_matches_independent_values() {
    let mut a = open();
    for i in 0..128u64 {
        let mut nodes = vec![json!([10, 0]), json!([10, 1])];
        let mut values = vec![i, 127 - i];
        let mut t = i + 83;
        for _ in 0..48 {
            t = t.wrapping_mul(2862933555777941757).wrapping_add(3037000493);
            let l = values.len() - 1;
            let r = (t as usize >> 5) % (l + 1);
            let (x, y) = (values[l], values[r]);
            let (op, val) = match t % 4 {
                0 => (36, x.min(y)),
                1 => (37, x.max(y)),
                2 => (44, x.abs_diff(y)),
                _ => (43, x.saturating_sub(y)),
            };
            nodes.push(json!([op, l, r]));
            values.push(val);
        }
        nodes.push(json!([32, 0, 49]));
        nodes.push(json!([48, 50]));
        nodes.push(json!([48, 1]));
        let rep = ask(&mut a, json!([19, [1, 0, [], nodes]]));
        let src = serde_json::from_value::<Vec<u8>>(rep[1].clone()).unwrap();
        let p = compile(&src).unwrap();
        let mut k = p.kernel().unwrap();
        assert_eq!(
            k.apply(&values[..2]).unwrap(),
            [values[0] + values[49], values[1]]
        );
    }
}

struct Dir(PathBuf);
impl Drop for Dir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
#[test]
fn persistence_and_stale_writer() {
    let path = std::env::temp_dir().join(format!(
        "zyme-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    fs::create_dir(&path).unwrap();
    let dir = Dir(path);
    let open = || Agent::open(Some(&dir.0));
    let mut first = open().unwrap();
    let mut old = open().unwrap();
    let def = json!([1, [1], 1, 0, [], [[34, 0, 0]], [[[3], [], 9]]]);
    let key = ask(&mut first, json!([16, def]))[1].clone();
    assert_eq!(old.request(&json!([16, def])), Err((19, 0)));
    assert!(old.request(&json!([18, key])).is_err());
    assert_eq!(ask(&mut old, json!([25])), json!([25, 17]));
    assert_eq!(ask(&mut old, json!([18, key]))[2], def);
    let mut second = open().unwrap();
    assert_eq!(ask(&mut second, json!([18, key]))[2], def);
    fs::write(dir.0.join("0"), b"[[null,[]]]").unwrap();
    assert!(open().is_err());
}

fn words(values: &[u64]) -> Vec<u8> {
    values.iter().copied().flat_map(u64::to_le_bytes).collect()
}

#[test]
fn packed_jobs_match_graph_including_external_snapshot() {
    let mut a = open();
    let info = ask(&mut a, json!([51]));
    for id in 0..9 {
        let src: Vec<u8> =
            serde_json::from_value(ask(&mut a, json!([29, id]))[2][3].clone()).unwrap();
        let plan = compile(&src).unwrap();
        let row = &info[3][id];
        let n = row[1].as_u64().unwrap() as usize;
        let m = row[2].as_u64().unwrap() as usize;
        let flags = row[3].as_u64().unwrap();
        assert_eq!(plan.arity() + plan.reads().len(), n);
        assert_eq!(row[5], usize::from(id == 4));
        assert_eq!(a.packed(id as u8, &[]), Ok(vec![]));
        let mut raw = vec![];
        let mut expected = vec![];
        for j in 0..135 {
            let mut xs: Vec<u64> = (0..n)
                .map(|i| {
                    let x = ((j + i * 23) % 127) as u64;
                    if flags & (1 << i) == 0 { x } else { x & 1 }
                })
                .collect();
            if id == 4 {
                xs[2] %= xs[3] + 1;
            }
            raw.extend(words(&xs));
            let answers = if id == 4 {
                vec![json!({"who":"p","has":xs[3]})]
            } else {
                vec![]
            };
            let out = plan.eval_with(&xs[..plan.arity()], &answers).unwrap();
            assert_eq!(out.len(), m);
            for (i, v) in out.iter().enumerate() {
                let value = if v[0] == 5 {
                    v[1].as_bool().unwrap() as u64
                } else {
                    v[1].as_u64().unwrap()
                };
                assert_eq!((row[4].as_u64().unwrap() >> i) & 1, u64::from(v[0] == 5));
                expected.extend(value.to_le_bytes());
            }
        }
        assert_eq!(a.packed(id as u8, &raw).unwrap(), expected);
        if flags != 0 {
            raw[8 * (67 * n + flags.trailing_zeros() as usize)] = 2;
            assert_eq!(a.packed(id as u8, &raw), Err((27, 67)));
        }
    }
}

#[test]
fn grouped_reduction_is_ordered_bounded_and_atomic() {
    let a = Agent::certified().unwrap();
    let mut input = Vec::new();
    let mut with_snapshot = Vec::new();
    let mut output = Vec::new();
    let mut quotes = Vec::new();
    for n in [0u32, 1, 64, 65, 199, 2] {
        let mut total = vec![0; 16];
        input.extend(n.to_le_bytes());
        with_snapshot.extend(n.to_le_bytes());
        with_snapshot.extend(words(&[17, 400]));
        for i in 0..n {
            let amount = u64::from(i % 31 + 1);
            let bit = u64::from(i % 2);
            total.extend(words(&[amount, bit]));
            total = a.packed(3, &total).unwrap();
            for buf in [&mut input, &mut with_snapshot] {
                buf.extend(amount.to_le_bytes());
                buf.push(bit as u8);
            }
        }
        output.extend(&total);
        quotes.extend(&total);
        total.extend(words(&[17, 400]));
        quotes.extend(a.packed(4, &total).unwrap());
    }
    assert_eq!(a.packed(67, &input), Ok(output));
    assert_eq!(a.packed(68, &with_snapshot), Ok(quotes));
    input.pop();
    assert_eq!(a.packed(67, &input), Err((9, 5)));
    input.push(2);
    assert_eq!(a.packed(67, &input), Err((27, 5)));
    assert_eq!(a.packed(68, &[0; 19]), Err((9, 0)));
    let mut overflow = vec![0, 0, 0, 0, 2, 0, 0, 0];
    overflow.extend(u64::MAX.to_le_bytes());
    overflow.push(0);
    overflow.extend(1u64.to_le_bytes());
    overflow.push(1);
    assert_eq!(a.packed(67, &overflow), Err((7, 1)));
    assert_eq!(a.packed(67, &[0; 4]), Ok(vec![0; 16]));
    assert!(matches!(a.packed(0, &vec![0; 16 * 300_000]), Err((4, _))));
}
