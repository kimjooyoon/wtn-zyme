use super::*;

#[test]
fn compare_requires_shared_reference() {
    let rows = std::array::from_fn(|i| [i as u64, (i % 2) as u64, 10000, 20000, 5, 7]);
    let mut other = rows;
    other[30][4] = 1;
    assert_eq!(
        binding::contrast(&rows, &other).unwrap()[30],
        [30, 0, 5, 7, 1, 7]
    );
    for n in 0..4 {
        let mut bad = other;
        bad[30][n] += 1;
        assert!(binding::contrast(&rows, &bad).is_none());
    }
}

use crate::{Result, Review};
fn history_data(hold: bool) -> Result<(Graph, Value)> {
    let source = "a".repeat(64);
    let digest = "b".repeat(64);
    let epoch = hash(format!("{source}:{digest}").as_bytes());
    let mut pages = vec![json!([
        "source",
        [source, 17, 1, "contract"],
        "arm64_linux",
        "d".repeat(64)
    ])];
    let mut index = Index::default();
    let mut events = vec![Value::Null; 14];
    let mut cards = Vec::new();
    for spec @ (name, op, slot, base, _) in TABLES.into_iter().filter(|t| t.1 == 120 || t.1 == 146)
    {
        let shape = if op == 146 {
            "saved_129_with_120"
        } else {
            "prepared_inputs"
        };
        pages.push(json!([
            name,
            "contract",
            "wtn.snapshot_prefixes",
            op,
            shape
        ]));
        let mut cases = vec![Value::Null; 6];
        let mut samples = Vec::new();
        let mut scores = Vec::new();
        for (i, part) in PARTS.into_iter().enumerate() {
            let id = i * 5;
            let shared = "e".repeat(64);
            let fields = [3, 4, 5, 6, 7];
            let mut row = json!([name, "case", id, shared, fields, 10, "reply", 42]);
            let mut key = json!(["head", shared, "mode", "input", fields]);
            if op == 146 {
                for value in [&mut row, &mut key] {
                    value.as_array_mut().unwrap().push(json!([3, 7, 23, 11]));
                }
            }
            cases[id] = json!([key, 10, "reply", 42]);
            pages.push(row);
            let ptr = format!("/ledger/raw/phase/3/{slot}/2/{i}/1");
            let mut pairs: [Row; PAIRS] =
                std::array::from_fn(|j| [j as u64, (j % 2) as u64, 20000, 8192000, 20, 8192]);
            if i == 1 && hold {
                pairs[30][5] = 9000;
            }
            samples.push(json!([id, pairs]));
            index.insert(name, part, ptr.clone(), &pairs, "fixture")?;
            let m = choice::assess(&pairs).unwrap();
            pages.push(json!([name, part, id, ptr]));
            for j in 0..2 {
                pages.push(json!([
                    name,
                    part,
                    op,
                    m["metrics"][j],
                    m["baseline"][j],
                    m["candidate"][j],
                    m["ratio_milli"][j]
                ]));
            }
            pages.push(json!([
                name,
                part,
                op,
                m["eligible"],
                m["reasons"],
                m["speed_1000x"],
                m["memory_1000x"]
            ]));
            scores.push(m);
        }
        events[slot] = json!([op, cases, samples]);
        pages.push(json!([name, "route", phase::route(op, base, &scores)]));
        cards.push(spec);
    }
    let events = Value::Array(events);
    index.2 = Some(Box::new(Book {
        source: pages[0].clone(),
        cards: cards
            .into_iter()
            .map(|spec| Card::build(&index, &events, &pages, spec).unwrap())
            .collect(),
    }));
    Ok((
        Graph {
            epoch,
            review: Some(Review { source, digest }),
            ledger: Some(Value::Array(pages)),
            paired: index,
            ..Graph::default()
        },
        events,
    ))
}

#[test]
fn stamp_is_not_a_ticket_or_an_opcode() -> Result<()> {
    let (mut g, _) = history_data(false)?;
    let mut stamps = std::collections::BTreeSet::new();
    for (table, op, _, _, host) in TABLES.into_iter().filter(|t| t.1 == 120 || t.1 == 146) {
        let q = json!(["work", ["decide", table], 4096]);
        let p = g.ask(&q).unwrap();
        let row = &p[3][1][4];
        assert_eq!(row["subject"], host);
        assert_eq!(row["selected"], op);
        for k in ["speed_1000x", "memory_1000x"] {
            assert_eq!(row[k], true)
        }
        for k in ["dispatch", "promote", "retry"] {
            assert_eq!(row[k], false)
        }
        assert_eq!(row["authority"], json!([]));
        for x in [3, 4] {
            let stamp = &p[3][x][1];
            assert!(stamps.insert(stamp.as_str().unwrap().to_owned()));
            for name in ["ledger", table] {
                let r = query(&g, &[json!(name), stamp.clone()]).unwrap();
                assert_eq!(r[1][1], table);
                assert_eq!(r[3], p[3][x]);
            }
            let wrong = if table == "event_history" {
                "event_resume"
            } else {
                "event_history"
            };
            assert_eq!(
                query(&g, &[json!(wrong), stamp.clone()]).unwrap()[0][0],
                "hold"
            );
        }
    }
    assert_eq!(stamps.len(), 6);
    assert!(query(&g, &[json!("ledger"), json!("train")]).is_none());
    assert_eq!(
        query(&g, &[json!("ledger"), json!("e".repeat(64))]).unwrap()[0][0],
        "hold"
    );
    let old = query(&g, &[json!("ledger")]).unwrap();
    assert_eq!(old.len(), 5);
    g.epoch.push('0');
    assert!(query(&g, &[json!("ledger")]).is_none());
    Ok(())
}

#[test]
fn holdout_overrides_fast_train_and_refers_to_exact_pairs() -> Result<()> {
    let (g, _) = history_data(true)?;
    let label = json!("history_join");
    let rows = query(&g, std::slice::from_ref(&label)).unwrap();
    assert_eq!(rows[1][4]["selected"], Value::Null);
    assert_eq!(rows[1][4]["speed_1000x"], false);
    assert_eq!(rows[1][4]["memory_1000x"], false);
    assert_eq!(
        rows[2],
        json!([
            "hold",
            "candidate_peak_bytes_spread",
            ["work", ["decide", label, "holdout"]]
        ])
    );
    let detail = query(&g, &[label, json!("holdout")]).unwrap();
    assert_eq!(detail[2][4], json!([[5, 0, 8192], [5, 30, 9000]]));
    for point in detail[2][4].as_array().unwrap() {
        let q = json!(["work", ["pairs", "history_join", "holdout", point[1]]]);
        assert!(detail.contains(&q));
        let data = g.ask(&q).unwrap();
        assert_eq!(data[3][3][5], point[2]);
    }
    Ok(())
}

#[test]
fn refuse_changed_costs_mixed_pointers_duplicate_pages_and_changed_scope() -> Result<()> {
    let (g, events) = history_data(false)?;
    let rows = g.ledger.as_ref().unwrap().as_array().unwrap();
    let spec = TABLES[9];
    let i = rows.iter().position(|r| r[0] == spec.0).unwrap();
    for n in 0..9 {
        let mut pages = rows.clone();
        let mut raw = events.clone();
        match n {
            0 => pages[i][4] = json!("prepared_inputs"),
            1 => pages[i + 1][3] = json!("f".repeat(64)),
            2 => pages[i + 2][3] = json!("/ledger/raw/phase/3/4/2/0/1"),
            3 => pages[i + 3][5][4] = json!(21),
            4 => pages[i + 5][6] = json!(false),
            5 => pages.push(pages[i + 2].clone()),
            6 => pages[i + 11][2]["retry"] = json!(true),
            7 => raw[13][2][1][0] = json!(0),
            _ => {
                pages.remove(i + 7);
            }
        };
        assert!(Card::build(&g.paired, &raw, &pages, spec).is_none(), "{n}");
    }
    Ok(())
}

#[test]
fn no_gain_needs_both_metrics_and_a_faster_program_cannot_regress_vs_windows() {
    let mut rows: [Row; PAIRS] =
        std::array::from_fn(|i| [i as u64, (i % 2) as u64, 100, 200, 97, 194]);
    let m = choice::assess(&rows).unwrap();
    let w = Witness::first(&rows, &m, false).unwrap().unwrap();
    assert_eq!(w.reason, "no_drop_gt_3pct");
    assert_eq!(
        w.points.as_ref(),
        [[2, 0, 100], [4, 0, 97], [3, 0, 200], [5, 0, 194]]
    );
    assert!(binding::no_loss(&m).unwrap());
    for row in &mut rows {
        row[4] = 50;
    }
    let mut previous = rows;
    previous[30][4] = 48;
    assert_eq!(choice::assess(&rows).unwrap()["eligible"], true);
    let peer = binding::contrast(&previous, &rows).unwrap();
    let m = choice::assess(&peer).unwrap();
    assert!(!binding::no_loss(&m).unwrap());
    let w = Witness::first(&peer, &m, true).unwrap().unwrap();
    assert!(w.peer);
    assert_eq!(w.points.as_ref(), [[2, 30, 48], [2, 0, 50]]);
}
