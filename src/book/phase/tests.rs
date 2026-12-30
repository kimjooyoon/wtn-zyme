use super::*;

fn code(mask: u8, rows: Value) -> Vec<u8> {
    let result = compile(&json!("a".repeat(64)), &json!(mask), &rows, &json!(65536)).unwrap();
    hex::decode(result[5].as_str().unwrap()).unwrap()
}

#[test]
fn all_masks_preserve_order_weight_missing_and_legend() {
    let labels = [Some("paid"), None, Some("paid"), Some("doubted")];
    for n in 1..=4u16 {
        for copies in [1, 2, 17, 18, 32] {
            for mask in 1..=7 {
                let bytes = code(mask, json!([[3, -1, 4, copies], [0, 0, 1, n]]));
                let plan = Plan::open(&bytes, &seal(&bytes)).unwrap();
                assert_eq!(plan.bounds(), [0, 3]);
                let mut calls = 0;
                let result = plan
                    .render(23, |id| {
                        calls += 1;
                        labels[id as usize]
                    })
                    .unwrap();
                let mut out = serde_json::Deserializer::from_slice(&result).into_iter::<Value>();
                assert_eq!(calls, 5);
                let codes = format!(
                    "{}{}{}{}",
                    "A".repeat(copies),
                    "B".repeat(copies),
                    "C".repeat(copies),
                    "B".repeat(copies + n as usize)
                );
                let legend = json!({"A":"doubted","B":"paid","C":null});
                if mask & 1 != 0 {
                    assert_eq!(
                        out.next().unwrap().unwrap(),
                        json!({"counts":{"doubted":copies,"missing":copies,"paid":2*copies+n as usize},"day":23})
                    );
                }
                for k in [2, 4] {
                    if mask & k == 0 {
                        continue;
                    }
                    let row = out.next().unwrap().unwrap();
                    assert_eq!(row["legend"], legend);
                    if k == 4 && codes.len() > 38 {
                        assert_eq!(row["codes"], "ABCB");
                        assert_eq!(
                            row["ends"],
                            json!([copies, 2 * copies, 3 * copies, codes.len()])
                        );
                    } else {
                        assert_eq!(row["codes"], codes);
                        assert!(row.get("ends").is_none());
                    }
                }
                assert!(out.next().is_none());
            }
        }
    }
}

#[test]
fn sealed_frame_is_bounded_before_reading() {
    let rev = json!("a".repeat(64));
    let make = |rows: Value| compile(&rev, &json!(7), &rows, &json!(0));
    let rows = json!([[65535, -2, 32768, 1]]);
    let meta = make(rows.clone()).unwrap();
    assert!(meta[5].is_null());
    assert_eq!(meta[2], json!([7, 32768, 32768, [1, 65535]]));
    let bytes = code(7, rows);
    assert_eq!(bytes.len(), 45);
    let tag = seal(&bytes);
    for i in 0..bytes.len() {
        let mut other = bytes.clone();
        other[i] ^= 1;
        assert!(Plan::open(&other, &tag).is_err());
        assert!(Plan::open(&bytes[..i], &seal(&bytes[..i])).is_err());
    }
    let mut tail = bytes.clone();
    tail.push(0);
    assert!(Plan::open(&tail, &seal(&tail)).is_err());
    for invalid in [
        json!([]),
        json!([[0, 0, 2, 1]]),
        json!([[0, 1, 1, 1]]),
        json!([[0, 1, 0, 1]]),
        json!([[0, 0, 1, 0]]),
        json!([[0, -1, 2, 1]]),
        json!([[65535, 1, 2, 1]]),
        json!([[0, 2147483647, 65535, 65535]]),
        json!([[0, -2147483648i64, 65535, 1]]),
        json!([[0, 1, 32768, 2]]),
        json!([[0, 0, 1, 32768], [1, 0, 1, 1]]),
        json!([[0, 0, 1, 1, 1]]),
        json!(vec![[0, 0, 1, 1]; 513]),
    ] {
        assert!(make(invalid).is_err());
    }
    for bad in [json!(0), json!(8), json!("4"), json!(256)] {
        assert!(compile(&rev, &bad, &json!([[1, 0, 1, 1]]), &json!(100)).is_err());
    }
}

#[test]
fn strict_compression_boundary_and_full_width_distinct_ids() {
    for n in [17, 18, 32768] {
        let frame = code(4, json!([[65535, 0, 1, n]]));
        let plan = Plan::open(&frame, &seal(&frame)).unwrap();
        let mut visits = 0;
        let response = plan
            .render(0, |_| {
                visits += 1;
                None
            })
            .unwrap();
        assert_eq!(visits, 1);
        let v: Value = serde_json::from_slice(&response).unwrap();
        if n == 17 {
            assert_eq!(v["codes"], "A".repeat(n));
            assert!(v.get("ends").is_none());
        } else {
            assert_eq!(v["codes"], "A");
            assert_eq!(v["ends"], json!([n]));
        }
    }
    let frame = code(1, json!([[0, 65535, 2, 2], [65535, -65535, 2, 1]]));
    let plan = Plan::open(&frame, &seal(&frame)).unwrap();
    assert_eq!(
        plan.segments().collect::<Vec<_>>(),
        [(0, 2), (65535, 2), (65535, 1), (0, 1)]
    );
    let (_, n) = plan
        .segments()
        .fold((0, 0), |(i, n), (_, weight)| (i + 1, n + weight));
    assert_eq!(n, 6);
}

#[test]
fn adaptive_expansion_covers_each_prefix_without_revisiting_labels() {
    let names = [None, Some("paid"), Some("cancelled")];
    for number in 0..729usize {
        let mut word = number;
        let mut data = vec![];
        let mut dense = String::new();
        let mut labels = vec![];
        let mut legend = json!({});
        let mut totals = json!({});
        let mut compact = String::new();
        let mut ends = Vec::new();
        for i in 0..6 {
            let idx = word % 3;
            word /= 3;
            let n = 1 + ((number + i * 11) % 12);
            data.push([idx, 0, 1, n]);
            let slot = labels.iter().position(|&s| s == idx).unwrap_or_else(|| {
                let slot = labels.len();
                labels.push(idx);
                legend[(char::from(b'A' + slot as u8)).to_string()] = json!(names[idx]);
                slot
            });
            let key = names[idx].unwrap_or("missing");
            totals[key] = json!(totals[key].as_u64().unwrap_or(0) + n as u64);
            let c = char::from(b'A' + slot as u8);
            dense.extend(std::iter::repeat_n(c, n));
            if !compact.ends_with(c) {
                compact.push(c);
                ends.push(0);
            }
            *ends.last_mut().unwrap() = dense.len();
        }
        let day = u64::MAX;
        let full = json!({"codes":dense,"day":day,"legend":legend});
        let packed = if 10 + 7 * ends.len() < dense.len() {
            json!({"codes":compact,"day":day,"ends":ends,"legend":legend})
        } else {
            full.clone()
        };
        let counts = json!({"day":day,"counts":totals});
        let mut bytes = code(1, json!(data));
        for mask in 1..=7 {
            bytes[2] = mask;
            let plan = Plan::open(&bytes, &seal(&bytes)).unwrap();
            let mut ids = data.iter();
            let out = plan
                .render(day, |id| {
                    assert_eq!(ids.next().unwrap()[0], usize::from(id));
                    names[id as usize]
                })
                .unwrap();
            assert!(ids.next().is_none());
            let mut expected = vec![];
            for (i, row) in [&counts, &full, &packed].into_iter().enumerate() {
                if mask & (1 << i) != 0 {
                    serde_json::to_writer(&mut expected, row).unwrap();
                    expected.push(10);
                }
            }
            assert_eq!(out, expected, "{mask} {number}");
            assert_eq!(out.capacity(), out.len());
        }
    }
}

#[test]
fn escaping_and_symbol_cap_are_preserved() {
    let frame = code(7, json!([[0, 1, 3, 11]]));
    let names = [Some("a\n\""), None, Some("z\\")];
    let x = Plan::open(&frame, &seal(&frame))
        .unwrap()
        .render(2, |id| names[id as usize])
        .unwrap();
    let mut rows = serde_json::Deserializer::from_slice(&x).into_iter::<Value>();
    assert_eq!(rows.next().unwrap().unwrap()["counts"]["a\n\""], 11);
    assert_eq!(rows.next().unwrap().unwrap()["legend"]["C"], "z\\");
    assert_eq!(rows.next().unwrap().unwrap()["legend"]["B"], Value::Null);
    let frame = code(4, json!([[0, 1, 13, 4]]));
    let values: Vec<_> = (0..13).map(|i| i.to_string()).collect();
    assert_eq!(
        Plan::open(&frame, &seal(&frame))
            .unwrap()
            .render(1, |id| Some(&values[id as usize])),
        Err((31, 0))
    );
}

#[test]
fn immutable_sparse_matches_dense_for_order_masks_gaps_and_weights() {
    for (low, stride, len, weight) in [
        (0, 1, 32768, 1),
        (0, 1, 4096, 1),
        (0, 1, 1024, 32),
        (427, 7, 128, 256),
        (65535 - 127 * 511, 511, 128, 1),
    ] {
        for backward in [false, true] {
            let hi = low + stride * (len - 1);
            let (first, step) = if backward {
                (hi, -stride)
            } else {
                (low, stride)
            };
            for mask in 1..=7 {
                let frame = code(mask, json!([[first, step, len, weight]]));
                let plan = Plan::open(&frame, &seal(&frame)).unwrap();
                for (limit, count, max_rank) in [
                    (Some(0), 0, -1),
                    (Some(8), 8, 7),
                    (Some(9), 8, 7),
                    (Some(1), 1, len - 1),
                    (Some(32), 32, 62),
                    (Some(33), 32, 62),
                    (Some(u64::MAX), 8, 7),
                    (None, 8, 7),
                ] {
                    let label = |id: u16| {
                        let offset = i32::from(id) - low;
                        assert!(offset >= 0 && offset % stride == 0 && i32::from(id) <= hi);
                        let rank = offset / stride;
                        let hit = if count == 1 {
                            rank == max_rank
                        } else if count == 32 {
                            rank <= max_rank && rank % 2 == 0
                        } else {
                            rank <= max_rank
                        };
                        hit.then_some(["open", "given", "given", "doubted"][rank as usize % 4])
                    };
                    let expected = plan.render(u64::MAX, label);
                    let mut visits = 0;
                    let actual = plan.render_snapshot(
                        u64::MAX,
                        || limit,
                        |id| {
                            visits += 1;
                            label(id)
                        },
                    );
                    assert_eq!(actual.unwrap(), expected.unwrap());
                    let stop = limit == Some(count) && count <= 32;
                    assert_eq!(visits, if stop { max_rank + 1 } else { len });
                }
            }
        }
    }
}

#[test]
fn snapshot_cannot_count_overlaps_twice_or_mask_bad_labels() {
    for spans in [
        json!([[3, 1, 127, 1]]),
        json!([[7, 1, 256, 1], [7, 1, 256, 1], [7, 0, 1, 9]]),
    ] {
        let frame = code(7, spans);
        let plan = Plan::open(&frame, &seal(&frame)).unwrap();
        let mut visited = vec![];
        let result = plan.render_snapshot(
            9,
            || unreachable!(),
            |id| {
                visited.push(id);
                (id == 7).then_some("paid")
            },
        );
        assert_eq!(visited, plan.segments().map(|s| s.0).collect::<Vec<_>>());
        assert_eq!(result, plan.render(9, |id| (id == 7).then_some("paid")));
    }
    let frame = code(7, json!([[511, -1, 512, 1]]));
    let plan = Plan::open(&frame, &seal(&frame)).unwrap();
    let labels: Vec<_> = (0..13).map(|i| i.to_string()).collect();
    let read = |id| labels.get(usize::from(id)).map(String::as_str);
    assert_eq!(plan.render(2, read), Err((31, 0)));
    assert_eq!(plan.render_snapshot(2, || Some(13), read), Err((31, 0)));
}
