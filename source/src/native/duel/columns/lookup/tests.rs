use super::*;
use crate::Graph;

#[test]
fn pinned_receipt_replays_the_author_program_and_matches_compact_host_output() -> Result<()> {
    let original = reference();
    let mut compact = serde_json::to_vec(&original)?;
    compact.push(10);
    assert_eq!(checked_source(&compact)?, original);
    assert_eq!(checked_source(ORIGINAL)?, original);
    let mut other = original;
    other["affected"][16] = json!([]);
    assert!(checked_source(&serde_json::to_vec(&other)?).is_err());
    assert!(checked_source(br#"{"v":1,"v":2}"#).is_err());
    Ok(())
}
fn reference() -> Value {
    crate::record::record(ORIGINAL).unwrap()
}
fn graph(v: &Value) -> Graph {
    let mut g = Graph::default();
    for (i, k) in ["formal", "wtn"].iter().enumerate() {
        g.repos
            .insert(k.to_string(), v["pins"][i].as_str().unwrap().to_owned());
    }
    g.ledger = Some(json!([["lookup", "table", v]]));
    g
}
fn ask(g: &Graph, q: Value) -> Option<Vec<Value>> {
    view::query(g, q.as_array()?)
}

#[test]
fn exact_pinned_origins_reach_the_recorded_consumer_masks_and_unknowns_hold() {
    let v = reference();
    let mut g = graph(&v);
    let paths = v["paths"].as_array().unwrap();
    for row in v["symbols"].as_array().unwrap() {
        let found = ask(&g, json!(["find", row[0]])).unwrap();
        assert_eq!(found.len(), 2);
        assert_eq!(found[1][0], row[0]);
        assert_eq!(found[1][2], json!([row[2], row[3]]));
        assert_eq!(found[1][5], row[4]);
        let impact = ask(&g, json!(["affected", [found[1][1]]])).unwrap();
        assert!(impact.len() > 1);
    }
    let hits = ask(&g, json!(["find", "mcp::claims::"])).unwrap();
    assert_eq!(hits.len(), 4);
    for mask in 0..32 {
        let mut files: Vec<_> = paths
            .iter()
            .enumerate()
            .filter_map(|(i, p)| (mask & (1 << i) != 0).then_some(p))
            .collect();
        let answer = ask(&g, json!(["affected", files])).unwrap();
        assert_eq!(answer[0][4]["skip_checks"], false);
        let set = v["affected"][mask].as_array().unwrap();
        assert_eq!(answer.len(), 1 + set.len());
        for (i, k) in set.iter().enumerate() {
            let expected = v["nodes"][number(k).unwrap() - 100][0]
                .as_str()
                .unwrap()
                .replace('/', "#");
            assert_eq!(answer[i + 1][0], expected);
            assert_eq!(answer[i + 1][2], json!(["links", expected]));
        }
        files.reverse();
        assert_eq!(ask(&g, json!(["affected", files])).unwrap(), answer);
    }
    for query in [
        json!(["find", v["miss"]]),
        json!(["affected", [paths[0], "other"]]),
    ] {
        let hold = ask(&g, query).unwrap();
        assert_eq!(hold.len(), 1);
        assert_eq!(hold[0][0], "hold");
    }
    assert!(ask(&g, json!(["affected", [paths[0], paths[0]]])).is_none());
    assert!(ask(&g, json!(["find", "bad name"])).is_none());
    let test = json!(["affected", [paths[4]]]);
    g.repos.insert("formal".into(), "f".repeat(40));
    assert!(ask(&g, test.clone()).is_none());
    let mut replaced = v.clone();
    replaced["affected"][16] = json!([]);
    assert!(ask(&graph(&replaced), test.clone()).is_none());
    assert_eq!(ask(&Graph::default(), test).unwrap()[0][1], "unmeasured");
}

#[test]
fn all_previews_and_rejections_agree_for_both_column_codecs() -> Result<()> {
    let v = reference();
    let data = Data::parse(&v)?;
    let mut jobs = vec![];
    index::append(&mut jobs, &data)?;
    delta::append(&mut jobs, &data)?;
    let proof = proof::run(&jobs, &data)?;
    assert_eq!(proof[1], 384);
    let mut negative = 0;
    for j in &jobs {
        let rows = json!([[j["op"], j["args"]]]);
        let expected = if j["valid"] == true {
            Some(serde_json::to_vec(
                &json!([71,1,[[{"authority":"none","dispatch":false,"preview":j["want"]}]]]),
            )?)
        } else {
            negative += 1;
            None
        };
        assert_eq!(
            Agent::stream_bundle(&serde_json::to_vec(&(71, &rows))?),
            expected,
            "{}",
            j["op"]
        );
        for image in [
            Agent::column_frame(&rows).unwrap(),
            Agent::indexed_frame(&rows).unwrap(),
        ] {
            assert_eq!(
                Agent::stream_columns(&serde_json::to_vec(&image)?),
                expected,
                "{}",
                j["op"]
            );
        }
    }
    assert_eq!([jobs.len(), negative], [1295, 156]);
    jobs.retain(|j| !(j["op"] == "fd_cut" && j["want"]["roots"] == json!([])));
    assert!(proof::run(&jobs, &data).is_err());
    Ok(())
}

#[test]
fn imported_time_requires_every_query_and_exact_ceiling_rank() -> Result<()> {
    let mut series = json!([null, (1..=128).map(|i| 1000 * i + 1).collect::<Vec<_>>()]);
    assert_eq!(p95(&series)?, 123);
    series[1][127] = json!(0);
    assert!(p95(&series).is_err());
    series[1].as_array_mut().unwrap().pop();
    assert!(p95(&series).is_err());
    let receipt = profile(json!({"reference":reference()}))?;
    assert!(p95(&receipt)? > 0);
    Ok(())
}
