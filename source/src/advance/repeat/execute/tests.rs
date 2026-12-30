use super::*;
use crate::{advance::repeat::mode, tool};

struct Fixture {
    row: Value,
    raw: Vec<u8>,
    code: Vec<u8>,
    answer: Vec<u8>,
}

fn tape(arm: u8) -> Result<Fixture> {
    let mut raw = vec![];
    let mut code = vec![];
    let mut answer = vec![];
    let mut step = 0;
    for n in [1, 12, 77] {
        let rows = Value::Array(
            (0..n)
                .map(|i| json!(["body_mode", [["2025-11-25", i % 2 == 0], "read", "body"]]))
                .collect(),
        );
        let (s, wire, _) = Agent::compile_previews(&rows, arm == 1).map_err(|_| "fixture")?;
        step = s;
        let plain = serde_json::to_vec(&(71, &rows))?;
        let reply = Agent::stream_bundle(&plain).ok_or("answer")?;
        for (dst, data) in [(&mut raw, plain), (&mut code, wire), (&mut answer, reply)] {
            dst.extend(data);
            dst.push(10);
        }
    }
    let row = json!([
        "optimize",
        "id",
        step,
        arm,
        (arm == 0).then_some("disagreement"),
        [3, 1],
        [raw.len(), code.len(), answer.len()],
        [hash(&raw), hash(&code), hash(&answer)],
        0
    ]);
    Ok(Fixture {
        row,
        raw,
        code,
        answer,
    })
}

#[test]
fn input_output_and_policy_all_bind_before_any_emission() -> Result<()> {
    let base = tape(0)?;
    let chosen = tape(1)?;
    assert_ne!(base.code, chosen.code);
    assert_eq!(base.answer, chosen.answer);
    for f in [&base, &chosen] {
        assert_eq!(from_bytes(&f.row, f.raw.clone())?, f.code);
        assert_eq!(from_bytes(&f.row, f.code.clone())?, f.code);
        assert_eq!(verify(&f.row, &f.code)?, f.answer);
        for (path, v) in [
            ("/3", json!(2)),
            ("/4", json!(false)),
            ("/5/0", json!(2)),
            ("/6/1", json!(f.code.len() + 1)),
            ("/6/2", json!(f.answer.len() - 1)),
            ("/6/2", json!(f.answer.len() + 1)),
            ("/7/1", json!(hash(&f.raw))),
            ("/7/2", json!(hash(&f.answer[..f.answer.len() - 1]))),
        ] {
            let mut r = f.row.clone();
            *r.pointer_mut(path).unwrap() = v;
            assert!(verify(&r, &f.code).is_err(), "{path}");
        }
        for mut input in [f.code.clone(), f.raw.clone()] {
            input.pop();
            assert!(from_bytes(&f.row, input).is_err());
        }
    }
    assert!(from_bytes(&chosen.row, base.code.clone()).is_err());
    assert!(from_bytes(&base.row, chosen.code.clone()).is_err());
    for bad in [&b"[3,0]\n"[..], b"[64,118,[]]\n", b"[71,[]]\n", b"\n", b""] {
        let mut input = base.code.clone();
        if bad.is_empty() {
            input.pop();
        } else {
            input.extend_from_slice(bad)
        }
        let mut r = base.row.clone();
        r[6][0] = json!(input.len());
        r[6][1] = json!(input.len());
        r[7][1] = json!(hash(&input));
        assert!(verify(&r, &input).is_err());
    }
    Ok(())
}

#[test]
fn raw_window_oracle_for_request_and_mcp_at_every_context_cut() -> Result<()> {
    let f = tape(1)?;
    let bound = Bound::new("e", &f.row, &f.answer)?;
    let g = Graph::default();
    let mut lines = f.answer.split(|&c| c == 10);
    for page in 0..3 {
        let y: Value = serde_json::from_slice(lines.next().unwrap())?;
        let n = y[2].as_array().unwrap().len();
        for i in [0, n - 1] {
            let expect = |stop: usize| {
                json!([
                    76,
                    page,
                    i,
                    n,
                    y[1],
                    stop,
                    &y[2].as_array().unwrap()[i..stop],
                    false
                ])
            };
            let key = json!(["replicate", "reply", bound.pin(), page, i, 3]);
            let call = |cap| {
                g.ask_bound(&json!(["work", key, cap]), Some(&bound))
                    .unwrap()
            };
            let stamp = call(4096)[0].clone();
            let page_for = |end| json!([stamp, 1, null, [expect(end)]]);
            let sizes = (i + 1..=(i + 3).min(n))
                .map(|j| (j, page_for(j).to_string().len() + 1))
                .collect::<Vec<_>>();
            for cap in (128..=660).chain([1024, 4096]) {
                let actual = call(cap);
                let best = sizes.iter().rev().find(|(_, size)| *size <= cap);
                let m = tool::answer_bound(
                    &g,
                    &json!({"op":"work","key":key,
                            "bytes":4096,"remaining":cap+103,"reserve":103}),
                    Some(&bound),
                )
                .unwrap();
                if let Some((j, _)) = best {
                    assert_eq!(actual, page_for(*j));
                    assert_eq!(actual, m);
                    assert!(actual.to_string().len() < cap);
                } else {
                    assert_eq!(actual, json!([-1, 4, sizes[0].1]));
                    assert_eq!(m, json!({"need":sizes[0].1}));
                }
            }
        }
    }
    Ok(())
}

#[test]
fn restart_only_matches_identical_program_and_both_observations() -> Result<()> {
    let a = tape(1)?;
    let b = tape(0)?;
    let x = Bound::new("ab", &a.row, &a.answer)?;
    let g = Graph::default();
    let open = json!(["work", ["replicate", "reply"], 128]);
    let header = g.ask_bound(&open, Some(&x)).unwrap();
    assert_eq!(header[3][0][0], x.pin());
    assert!(header.to_string().len() < 128 && !header[2].is_null());
    let q = json!(["work", ["replicate", "reply", x.pin(), 0, 0, 1], 256]);
    let next = json!(["work", open[1], 256, header[2]]);
    assert!(g.ask(&q).is_none());
    let first = g.ask_bound(&q, Some(&x)).unwrap();
    assert_eq!(first[3][0][0], 76);
    let again = Bound::new("ab", &a.row, &a.answer)?;
    assert_eq!(g.ask_bound(&q, Some(&again)).as_ref(), Some(&first));
    assert!(g.ask_bound(&next, Some(&again)).is_some());
    for y in [
        Bound::new("ba", &a.row, &a.answer)?,
        Bound::new("ab", &b.row, &b.answer)?,
    ] {
        assert!(g.ask_bound(&q, Some(&y)).is_none());
        assert!(g.ask_bound(&next, Some(&y)).is_none());
    }
    for (at, bad) in [
        (2, json!("")),
        (3, json!(3)),
        (4, json!(1)),
        (5, json!(0)),
        (5, json!(513)),
    ] {
        let mut k = q.clone();
        k[1][at] = bad;
        assert!(g.ask_bound(&k, Some(&x)).is_none());
    }
    let bad = json!(["work", q[1], 256, [first[0], 0]]);
    assert!(g.ask_bound(&bad, Some(&x)).is_none());
    Ok(())
}

#[test]
fn transport_is_selected_only_by_host_before_admission() {
    let ok = |v: &[&str]| mode(&v.iter().map(|s| s.to_string()).collect::<Vec<_>>());
    for m in ["0", "5", "17"] {
        assert!(ok(&["85", "task", "5", "1", m, "1"]));
        assert!(ok(&["85", "task", "5", "1", m, "f"]));
        assert_eq!(ok(&["85", "task", "5", "1", m, "-"]), m == "0");
    }
    for v in ["2", "01", "0.0", "84", "-1"] {
        assert!(!ok(&["85", "task", "5", "1", v, "1"]));
    }
    assert!(!ok(&["85", "task", "5", "1", "17", ""]));
    assert!(!ok(&["85", "task", "5", "1", "17"]));
}
