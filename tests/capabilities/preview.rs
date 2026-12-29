use super::*;
use wtn_zyme::preview::Rows;

fn expected(page: &Value, p: usize, start: usize, end: usize) -> Value {
    let data = page[2].as_array().unwrap();
    json!([
        76,
        p,
        start,
        data.len(),
        page[1],
        end,
        &data[start..end],
        false
    ])
}

#[test]
fn the_same_request_projects_pure_plain_column_index_and_joined_programs() {
    let mut a = fresh();
    let docs = all(&mut a, json!(["show", "preview_rows"]));
    let metering = all(&mut a, json!(["show", docs[2]["session"]]));
    assert_eq!(
        metering[2]["query"],
        json!(["work", ["preview_rows", "family"]])
    );
    let example = &docs[2]["example"];
    let result = a.request(example).unwrap();
    assert_eq!(result, expected(&a.request(&example[1]).unwrap(), 0, 0, 1));
    let rows = page(16);
    let mut jobs = vec![
        json!([71, rows]),
        Agent::column_frame(&rows).unwrap(),
        Agent::indexed_frame(&rows).unwrap(),
    ];
    let joined = group(&mut a, &[page(5), rows.clone()]);
    jobs.push(joined);
    for program in jobs {
        let full = a.request(&program).unwrap();
        let (p, old) = if program[1] == 118 {
            (1, &full[2][1])
        } else {
            (0, &full)
        };
        let want = expected(old, p, 7, 10);
        let n = bytes(&want).len() + 1;
        for (budget, end) in [(n - 1, 9), (n, 10), (n + 1, 10)] {
            let q = json!([76, program, p, 7, 12, budget]);
            let got = a.request(&q).unwrap();
            assert_eq!(got, expected(old, p, 7, end));
            assert!(bytes(&got).len() < budget);
            assert_eq!(
                serde_json::to_value(a.respond_json(&bytes(&q))).unwrap(),
                got
            );
        }
        assert_eq!(
            a.request(&json!([76, program, p, 15, 512, 4096])).unwrap(),
            expected(old, p, 15, 16)
        );
        for (idx, value) in [
            (2, json!(p + 1)),
            (3, json!(16)),
            (3, json!(-1)),
            (4, json!(513)),
            (4, json!(0)),
            (5, json!(4097)),
            (5, json!(63)),
        ] {
            let mut q = json!([76, program, p, 0, 1, 4096]);
            q[idx] = value;
            assert_eq!(a.request(&q), Err((27, idx)));
        }
    }
}

#[test]
fn projection_requires_a_valid_whole_program_even_after_the_requested_row() {
    let mut a = fresh();
    let valid = json!([71, page(4)]);
    let mut corrupt = valid.clone();
    corrupt[1][3][0] = "missing".into();
    let mut joined = group(&mut a, &[page(2), page(4)]);
    joined[6] = json!(1);
    for bad in [
        corrupt,
        joined,
        json!([75]),
        json!([46, []]),
        json!([76, valid, 0, 0, 1, 256]),
        json!([64, 119, [], 0, 0]),
    ] {
        assert_eq!(a.request(&json!([76, bad, 0, 0, 1, 256])), Err((27, 1)));
    }
    assert!(a.request(&json!([76, valid, 0, 0, 1, 256])).is_ok());
}

#[test]
fn every_split_and_joined_byte_boundary_retains_occurrence_and_order() {
    let values = (0..112)
        .map(|i| json!([i%3,["]],[",{"v":"a\\\"#\\n"}]]))
        .collect::<Vec<_>>();
    let pg = json!([71, 3, values]);
    let mut plain = bytes(&pg);
    plain.push(10);
    let split = plain.repeat(2);
    let joined = bytes(&json!([64, 118, [pg, pg]]));
    let mut scratch = vec![1];
    for wire in [&split, &joined] {
        let index = Rows::index(wire).unwrap();
        assert_eq!(index.counts().collect::<Vec<_>>(), [112, 112]);
        for p in [0, 1] {
            for start in [0, 8, 9, 10, 96, 99, 109, 111] {
                let full = (start + 1..=(start + 8).min(112))
                    .map(|end| bytes(&expected(&pg, p, start, end)))
                    .collect::<Vec<_>>();
                for cap in 64..=350 {
                    let r = index.select([p, start, 8, cap], &mut scratch);
                    if let Some(expected) = full.iter().rev().find(|b| b.len() < cap) {
                        r.unwrap();
                        assert_eq!(&scratch, expected);
                    } else {
                        assert_eq!(r, Err((27, 5)));
                        assert!(scratch.is_empty());
                    }
                }
            }
        }
    }
    for mut wire in [split, joined] {
        wire.extend_from_slice(b"[]");
        assert!(Rows::index(&wire).is_none());
    }
}

#[test]
fn large_rows_refuse_without_data_or_cursor_advance() {
    let raw = bytes(&json!([71, 2, [[1], ["x".repeat(4096)], [1]]]));
    let ix = Rows::index(&raw).unwrap();
    let mut v = vec![];
    ix.select([0, 0, 3, 4096], &mut v).unwrap();
    assert_eq!(v, b"[76,0,0,3,2,1,[[1]],false]");
    assert_eq!(ix.select([0, 1, 2, 4096], &mut v), Err((27, 5)));
    assert!(v.is_empty());
    ix.select([0, 2, 1, 64], &mut v).unwrap();
    assert_eq!(v, b"[76,0,2,3,2,3,[[1]],false]");
}
