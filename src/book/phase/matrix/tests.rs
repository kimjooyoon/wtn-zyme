use super::*;
mod storage;
use crate::Agent;
use std::collections::BTreeSet;

fn build(dims: Value, rows: &Value) -> (Vec<u8>, Value) {
    let out = compile(&[
        json!(135),
        json!("ac".repeat(32)),
        dims,
        rows.clone(),
        json!(1048576),
        json!(8192),
    ])
    .unwrap();
    (hex::decode(out[5].as_str().unwrap()).unwrap(), out)
}

fn check(
    book: &PhaseBook,
    labels: &[Option<&'static str>],
    base: [usize; 4],
    ranges: &[[usize; 3]],
) {
    let [start, step, count, repeat] = base;
    let (frame, compiled) = build(json!(base), &json!(ranges));
    let plan = Matrix::open(&frame, &seal(&frame)).unwrap();
    let mut cols = Vec::new();
    let ids: Vec<_> = (0..count)
        .map(|i| {
            let s = labels[start + step * i].unwrap_or("missing");
            if !cols.contains(&s) {
                cols.push(s)
            }
            cols.iter().position(|&e| e == s).unwrap()
        })
        .collect();
    let mut seen = BTreeSet::new();
    let mut rows = Vec::new();
    let mut points = 0;
    for &[off, n, d] in ranges {
        let mut row = vec![0; cols.len()];
        for j in 0..n {
            let k = off + d * j;
            seen.insert((d, k));
            row[ids[k]] += repeat;
            points += 1;
        }
        rows.push(row);
    }
    let expected = json!({"columns":cols,"rows":rows,"day":0,"revision":"ac".repeat(32)});
    let want = serde_json::to_vec(&expected).unwrap();
    assert_eq!(plan.indexed(book).unwrap(), want);
    assert_eq!(plan.snapshot(0, |i| labels[i as usize]).unwrap(), want);
    assert_eq!(plan.positions(), (count + points) * repeat);
    let cost = plan.prices();
    assert_eq!(cost[2], points);
    assert_eq!(cost[3], seen.len());
    assert_eq!(compiled[2][2], json!(cost));
    assert_eq!(
        plan.bounds(),
        [start as u16, (start + (count - 1) * step) as u16]
    );
}

#[test]
fn partitioned_prefix_vs_independent_expansion() {
    let mut book = PhaseBook::default();
    let mut labels = vec![None; 65536];
    book.apply([2, 7, 0, 5000000]).unwrap();
    for id in (0..65536usize).step_by(3).chain([65534]) {
        assert_eq!(book.apply([5, 7, id as u64, 12]).unwrap()[0], 1);
        labels[id] = Some("offered");
        if (id / 3) % 7 == 0 {
            assert_eq!(book.apply([6, 7, id as u64, 0]).unwrap()[0], 1);
            labels[id] = Some("cancelled");
        }
    }
    let mut state = 6u64;
    let mut draw = |n: usize| {
        state = state.wrapping_mul(6364136223846793005).wrapping_add(1);
        (state >> 32) as usize % n
    };
    for step in [1, 2, 3, 6, 7, 31, 63, 64, 65, 127, 999, 65535] {
        for size in [1, 7, 16, 17, 63, 64, 65, 125, 256] {
            let start = if step == 65535 { 0 } else { draw(128) };
            let count = ((65535 - start) / step + 1).min(769);
            let mut rows = vec![[0, count, 1]];
            for j in 1..size {
                if j % 5 == 0 {
                    rows.push(rows[draw(j)]);
                    continue;
                }
                let off = draw(count);
                let d = 1 + draw(9);
                rows.push([off, 1 + draw((count - off).div_ceil(d)), d]);
            }
            check(&book, &labels, [start, step, count, 32768 / count], &rows);
        }
    }
    check(
        &book,
        &labels,
        [32768, 1, 32768, 1],
        &[
            [0, 32768, 1],
            [32767, 1, 32768],
            [0, 16384, 2],
            [0, 16384, 2],
        ],
    );
    check(
        &book,
        &labels,
        [65535, 65535, 1, 32768],
        &[[0, 1, 32768]; 256],
    );
    let (frame, _) = build(json!([0, 1, 32768, 1]), &json!(vec![[0, 32768]; 256]));
    let plan = Matrix::open(&frame, &seal(&frame)).unwrap();
    assert_eq!(plan.prices(), [32768, 8421376, 8388608, 32768, 131072, 512]);
    assert_eq!(
        plan.indexed(&book).unwrap(),
        plan.snapshot(0, |i| labels[i as usize]).unwrap()
    );
}

#[test]
fn labels_follow_the_whole_base_even_outside_windows() {
    let (frame, _) = build(
        json!([0, 1, 256, 128]),
        &json!([[1, 3, 2], [3, 2, 2], [255, 1]]),
    );
    let read = Matrix::open(&frame, &seal(&frame)).unwrap();
    let names = [
        "a", "b", "c", "d", "e", "f", "g", "h", "i", "j", "k", "l", "m",
    ];
    let out: Value =
        serde_json::from_slice(&read.snapshot(99, |i| Some(names[i as usize % 12])).unwrap())
            .unwrap();
    assert_eq!(out["columns"], json!(names[..12]));
    assert_eq!(
        out["rows"][0],
        json!([0, 128, 0, 128, 0, 128, 0, 0, 0, 0, 0, 0])
    );
    assert_eq!(out["day"], 99);
    assert!(read.snapshot(1, |i| Some(names[i as usize % 13])).is_err());
}

#[test]
fn input_forms_caps_and_rejections() {
    let mut a = Agent::open(None).unwrap();
    let pin = "c1".repeat(32);
    let v = json!({"ids":{"first":"0","step":2,"count":30,"prefix":"c","grow":true},"windows":[[6,12],[4,12],[2,12],[0,12]],"repeat":100,"revision":pin});
    let run = |a: &mut Agent, v: &Value| a.request(&json!([64, 135, pin, v, 65536, 8192]));
    let target = run(&mut a, &v).unwrap();
    let n = target[3].as_u64().unwrap();
    let mut q = json!([
        64,
        135,
        pin,
        [0, 2, 30, 100],
        [[6, 12, 1, -2, 4]],
        65536,
        n * 2
    ]);
    assert_eq!(a.request(&q).unwrap(), target);
    q[6] = json!(n * 2 - 1);
    let partial = a.request(&q).unwrap();
    assert!(partial[5].is_null());
    assert_eq!(partial[4], target[4]);
    for (path, bad) in [
        ("/ids/first", json!("00")),
        ("/ids/grow", json!(false)),
        ("/ids/count", json!(0)),
        ("/ids/step", json!(0)),
        ("/ids/prefix", json!("a")),
        ("/windows", json!([])),
        ("/windows", json!(vec![[0, 1]; 257])),
        ("/windows/0", json!([2, 6, 0])),
        ("/windows/0", json!([2, 6, 6])),
        ("/windows/0", json!([0, 2, 1, 0, 5])),
        ("/repeat", json!(1093)),
        ("/revision", json!("de".repeat(32))),
    ] {
        let mut t = v.clone();
        *t.pointer_mut(path).unwrap() = bad;
        assert!(run(&mut a, &t).is_err(), "{path}")
    }
    for k in ["retain", "poll", "delta", "counts_only", "unexpected"] {
        let mut t = v.clone();
        t[k] = json!(false);
        assert!(run(&mut a, &t).is_err())
    }
    for w in [
        json!([[1, 0]]),
        json!([[0, 1, 32769]]),
        json!([[0, 1, 1, -1, 2]]),
        json!([[0, 1, 1, 0, 257]]),
        json!([[0, 1, 1, 0, 256], [0, 1]]),
    ] {
        q[4] = w;
        assert!(a.request(&q).is_err())
    }
    let f = hex::decode(target[5].as_str().unwrap()).unwrap();
    let tag = seal(&f);
    for i in 0..f.len() {
        let mut changed = f.clone();
        changed[i] ^= 1;
        assert!(Matrix::open(&changed, &tag).is_err());
        assert!(Matrix::open(&f[..i], &tag).is_err());
    }
    for i in [36, 38, 40, 42, 44, 48, 50] {
        let mut changed = f.clone();
        let len = if i == 36 { 4 } else { 2 };
        let begin = if i == 36 { 34 } else { i };
        changed[begin..begin + len].fill(if i == 38 { 255 } else { 0 });
        assert!(Matrix::open(&changed, &seal(&changed)).is_err(), "{i}");
    }
}
