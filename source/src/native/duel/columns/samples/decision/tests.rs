use super::*;
use crate::{Graph, Result, Review, hash};

fn fixture(hold: bool) -> Result<Graph> {
    let source = "a".repeat(64);
    let digest = "b".repeat(64);
    let epoch = hash(format!("{source}:{digest}").as_bytes());
    let mut pages = vec![json!([
        "source",
        [source, 11, 1, "contract"],
        "arm64_apple",
        "c".repeat(64)
    ])];
    let mut index = Index::default();
    let mut scores = [const { Value::Null }; 4];
    for (j, table) in TABLES.into_iter().enumerate() {
        pages.push(json!([
            table,
            "scope",
            (["wtn.add+snapshot", "144+142"][j]),
            145,
            "sum_elapsed_ns",
            "max_process_peak_B",
            "warm_files_cold_process",
            "supplied_grants",
            "no_fsync_ack",
            "equal_quote_120_142_ack_snapshot_file",
            "proof/ledger/event_session.smt2",
            PAIRS,
            300,
            "d".repeat(64)
        ]));
        for (i, part) in PARTS.into_iter().enumerate() {
            let mut rows: [Row; PAIRS] =
                std::array::from_fn(|k| [k as u64, (k % 2) as u64, 20000, 4096000, 20, 4096]);
            if hold && i == 1 && j == 1 {
                rows[30][2] = 19;
            }
            let ptr = json!([table, part]);
            index.insert(table, part, ptr.clone(), &rows, "fixture")?;
            let m = choice::assess(&rows).unwrap();
            for d in 0..2 {
                pages.push(json!([
                    table,
                    part,
                    m["metrics"][d],
                    m["baseline"][d],
                    m["candidate"][d],
                    m["ratio_milli"][d]
                ]));
            }
            pages.push(json!([
                table,
                part,
                "pairs",
                ptr,
                m["eligible"],
                m["reasons"]
            ]));
            scores[i * 2 + j] = m;
        }
    }
    for table in TABLES {
        pages.push(json!([
            table,
            "route",
            stages(&scores),
            "require_both",
            "host_grants_only"
        ]));
    }
    Ok(Graph {
        epoch,
        review: Some(Review { source, digest }),
        ledger: Some(Value::Array(pages)),
        paired: index,
        ..Graph::default()
    })
}

fn decision() -> Value {
    json!(["work", ["decide", "event_session"], 768])
}

#[test]
fn no_inferred_authority_missing_or_unbound_evidence() -> Result<()> {
    let ask = decision();
    assert_eq!(Graph::default().ask(&ask).unwrap()[3][0][0], "hold");
    for i in 0..7 {
        let mut g = fixture(false)?;
        let pages = g.ledger.as_mut().unwrap();
        match i {
            0 => pages[0][1][0] = json!("x"),
            1 => pages[0][1][1] = json!(0),
            2 => pages[2][3][0] = json!(1),
            3 => pages[15][2]["selected"] = Value::Null,
            4 => pages[16][2]["retry"] = json!(true),
            5 => {
                pages.as_array_mut().unwrap().remove(10);
            }
            _ => g.epoch.push('a'),
        }
        assert!(g.ask(&ask).is_none(), "{i}");
    }
    let mut g = fixture(false)?;
    let bad = g
        .paired
        .0
        .get_mut("session_split")
        .unwrap()
        .get_mut("train")
        .unwrap();
    let rows = std::array::from_fn::<_, PAIRS, _>(|i| {
        [i as u64, (i % 2) as u64, 20000, 4096000, 21, 4096]
    });
    bad.data = super::super::packed::Pairs::build(&rows)?;
    assert!(g.ask(&ask).is_none());
    Ok(())
}

#[test]
fn a_single_split_holdout_veto_links_to_the_exact_pair() -> Result<()> {
    for hold in [false, true] {
        let g = fixture(hold)?;
        let response = g.ask(&decision()).unwrap();
        assert!(response[2].is_null(), "{response}");
        let card = &response[3];
        let v = &card[1][2];
        assert_eq!(v["decision"], if hold { "holdout" } else { "validated" });
        assert_eq!(v["selected"], if hold { Value::Null } else { json!(145) });
        for k in ["speed_1000x", "memory_1000x"] {
            assert_eq!(v[k], !hold);
        }
        for k in ["dispatch", "promote", "retry"] {
            assert_eq!(v[k], false);
        }
        assert_eq!(v["authority"], json!([]));
        if hold {
            let follow = &card[2][2];
            assert_eq!(
                follow,
                &json!(["work", ["decide", "session_split", "holdout"]])
            );
            let detail = g.ask(follow).unwrap();
            assert!(detail[2].is_null());
            let lo = &detail[3][3][3];
            assert_eq!(*lo, 30);
            let mut call = detail[3][7].clone();
            call[1].as_array_mut().unwrap().push(lo.clone());
            let pair = g.ask(&call).unwrap();
            assert_eq!(pair[3][3], json!([30, 0, 19, 4096000, 20, 4096]));
        }
        assert_eq!(g.ask(&decision()).unwrap(), response);
        for bad in [
            json!([]),
            json!(["session_split"]),
            json!(["event_session", "test"]),
            json!(["event_session", "holdout", 0]),
        ] {
            assert!(query(&g, bad.as_array().unwrap()).is_none());
        }
    }
    Ok(())
}

#[test]
fn attached_report_keeps_the_gate_scope_through_the_epoch_change() -> Result<()> {
    let mut g = fixture(false)?;
    let review = g.review.as_ref().unwrap();
    g.data.nodes.insert(format!("evidence/{}", review.digest));
    g.report = Some(json!({"binding":{"graph":review.source,"run":11,"attempt":1}}));
    g.epoch = hash(format!("{}:{}", g.epoch, "d".repeat(64)).as_bytes());
    assert_eq!(g.ask(&decision()).unwrap()[3][1][2]["selected"], 145);
    for key in ["run", "attempt", "graph"] {
        let mut r = g.report.take().unwrap();
        let expected = r["binding"][key].take();
        g.report = Some(r);
        assert!(g.ask(&decision()).is_none());
        g.report.as_mut().unwrap()["binding"][key] = expected;
    }
    Ok(())
}

#[test]
fn comparison_scope_is_the_destination_of_the_verified_advance() -> Result<()> {
    let mut g = fixture(false)?;
    let sha = "e".repeat(40);
    g.repos.insert("wtn-zyme".into(), sha.clone());
    let origin = g.epoch.clone();
    let mut r = json!({"to":[sha,11,1],"hold":["minimum"],"dispatch":false,"authority":[]});
    g.comparison = Some(r.clone());
    assert!(g.ask(&decision()).is_none());
    g.epoch = crate::advance::comparison_epoch(&origin, &r)?;
    let answer = g.ask(&decision()).unwrap();
    assert_eq!(answer[3][1][2]["promote"], false);
    assert_eq!(answer[3][1][2]["dispatch"], false);
    for (j, other) in [json!("f".repeat(40)), json!(12), json!(2)]
        .into_iter()
        .enumerate()
    {
        let keep = r["to"][j].take();
        r["to"][j] = other;
        g.epoch = crate::advance::comparison_epoch(&origin, &r)?;
        g.comparison = Some(r.clone());
        assert!(g.ask(&decision()).is_none());
        r["to"][j] = keep;
    }
    Ok(())
}
