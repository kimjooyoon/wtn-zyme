use super::*;
use crate::book::phase::{Plan, seal};

fn expand(rows: &[Span]) -> Vec<u16> {
    let mut out = vec![];
    for s in rows {
        for j in 0..s.len {
            let v = i64::from(s.start) + i64::from(s.step) * i64::from(j);
            out.extend(std::iter::repeat_n(
                u16::try_from(v).unwrap(),
                usize::from(s.weight),
            ));
        }
    }
    out
}

fn compare(parts: &Value) {
    let src: Vec<_> = parts
        .as_array()
        .unwrap()
        .iter()
        .map(|v| parse(v, 0).unwrap())
        .collect();
    let input = expand(&src);
    let p = Packed::choose(parts).unwrap();
    let expected: usize = src.iter().map(|s| s.len as usize).sum();
    assert!(p.spans.len() <= src.len().min(512));
    assert!(p.visits <= expected);
    assert_eq!([p.positions, p.before], [input.len(), expected]);
    assert_eq!(expand(&p.spans), input);
    for (i, s) in p.spans.iter().enumerate() {
        s.end(i).unwrap();
    }
    if p.folded {
        assert_eq!(
            p.visits,
            1 + input.windows(2).filter(|w| w[0] != w[1]).count()
        );
    }
}

#[test]
fn all_short_ordered_lists_and_mixed_weight_chunks_preserve_every_position() {
    let atoms = json!([
        0,
        1,
        2,
        [0, 1, 3, 1],
        [65535, -21845, 4, 1],
        [0, 2, 5, 3],
        [2, 0, 1, 4],
        [3, -1, 2, 1]
    ]);
    let atoms = atoms.as_array().unwrap();
    for n in 1..=5 {
        for mut x in 0..atoms.len().pow(n) {
            let seq = (0..n)
                .map(|_| {
                    let v = atoms[x % atoms.len()].clone();
                    x /= atoms.len();
                    v
                })
                .collect();
            compare(&Value::Array(seq));
        }
    }
}

#[test]
fn fallback_avoids_wider_encoding_and_preserves_prior_seal() {
    let v = json!([[0, 1, 3, 1], [2, 1, 3, 1]]);
    compare(&v);
    let p = plan(&v, &json!(512)).unwrap();
    assert_eq!(p[2], json!([6, 6, 6, 2, false]));
    assert_eq!(p[4], v);
    let seq = json!([0, 1, 2, 2, 3, 4]);
    let p = plan(&seq, &json!(512)).unwrap();
    assert_eq!(p[2], json!([6, 6, 5, 3, true]));
    let limit = p[3].as_u64().unwrap();
    assert_eq!(plan(&seq, &p[3]).unwrap(), p);
    assert!(plan(&seq, &json!(limit - 1)).unwrap()[4].is_null());
    for mask in 1..=7 {
        let pin = [7; 32];
        let plain = super::super::encode(&pin, &json!(mask), &v).unwrap();
        assert_eq!(plain, frame(&v, &pin, mask).unwrap());
        let packed = frame(&seq, &pin, mask).unwrap();
        let a = Plan::open(&plain, &seal(&plain)).unwrap();
        let b = Plan::open(&packed, &seal(&packed)).unwrap();
        assert_eq!(a.bounds(), b.bounds());
        assert_eq!(a.revision(), b.revision());
        let read = |id| [Some("offered"), None, Some("cancelled")][id as usize % 3];
        assert_eq!(a.render(21, read).unwrap(), b.render(21, read).unwrap());
        assert!(Plan::open(&packed, &seal(&plain)).is_err());
    }
}

#[test]
fn compiled_limits_and_invalid_tails_never_return_partial_code() {
    for (seq, answer) in [
        (json!(vec![65535; 32768]), json!([[65535, 0, 1, 32768]])),
        (
            json!([[65535, -2, 32768, 1]]),
            json!([[65535, -2, 32768, 1]]),
        ),
        (
            json!([[0, 1, 2, 1], 2, [3, 1, 32765, 1]]),
            json!([[0, 1, 32768, 1]]),
        ),
        (
            json!([65535, 0, 1, 2, 3]),
            json!([[65535, -65535, 2, 1], [1, 1, 3, 1]]),
        ),
    ] {
        assert_eq!(plan(&seq, &json!(1024)).unwrap()[4], answer);
    }
    let arm: Vec<_> = (0..1024).map(|i| i % 2).collect();
    assert_eq!(Packed::choose(&json!(arm)).unwrap().spans.len(), 512);
    for bad in [
        json!([]),
        json!(null),
        json!([-1]),
        json!([65536]),
        json!([1.25]),
        json!([true]),
        json!([[1, 0, 2, 1]]),
        json!([[0, -1, 2, 1]]),
        json!([[1, 1, 1, 1]]),
        json!([[0, 2147483647, 65535, 1]]),
        json!([[1, 0, 1, 32768], 1]),
        json!([[1, 0, 1, 0]]),
        json!([1, [3, 2, 0, 4]]),
        json!((0..1025).map(|i| i % 2).collect::<Vec<_>>()),
        json!(vec![1; 32769]),
    ] {
        assert!(plan(&bad, &json!(0)).is_err());
        assert!(frame(&bad, &[0; 32], 7).is_err());
    }
}
