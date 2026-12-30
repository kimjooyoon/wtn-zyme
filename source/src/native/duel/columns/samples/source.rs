use super::super::super::phase;
use super::*;
pub(super) fn add(table: &mut Index, p: &Value) -> Result<()> {
    if let Some(runs) = p.get(19) {
        ranges(table, &p[1], &runs[1])?;
    }
    if let Some(w) = p.get(6) {
        for (i, id) in phase::wire::CASES.into_iter().enumerate() {
            for (key, arm, scope) in [
                ("phase_wire", 1, "compiler_release_json_stream_heap"),
                (
                    "phase_reuse",
                    2,
                    "compiler_release_residual_heap_setup_separate",
                ),
            ] {
                let rows: Vec<Row> = serde_json::from_value(w[2][i][arm].clone())?;
                table.insert(
                    key,
                    id,
                    format!("/ledger/raw/phase/6/2/{i}/{arm}"),
                    &rows,
                    scope,
                )?;
            }
        }
    }
    if let Some(records) = p.get(18) {
        for (i, name) in phase::source::CASES.into_iter().enumerate() {
            let rows: Vec<Row> = serde_json::from_value(records[1][i][2].clone())?;
            table.insert(
                "phase_source",
                name,
                format!("/ledger/raw/phase/18/1/{i}/2"),
                &rows,
                "same_stdin_140_ns_rss_B",
            )?;
        }
    }
    Ok(())
}

fn ranges(table: &mut Index, base: &Value, extra: &Value) -> Result<()> {
    for (i, id) in phase::ranges::cases() {
        let points = phase::reduce::rows(&base[i], &extra[i - 2])?;
        let refs = phase::ranges::refs(i);
        table.insert(
            "phase_ranges",
            id,
            refs.clone(),
            &points[0],
            "wtn_snapshot_vs_prepared_125",
        )?;
        table.insert(
            "phase_ranges_index",
            id,
            refs,
            &points[1],
            "same_frame_112_vs_125",
        )?;
    }
    Ok(())
}

#[test]
fn two_comparisons_share_exactly_one_measured_candidate_per_ordered_snapshot() -> Result<()> {
    let mut base = vec![Value::Null; 2];
    let mut extra = vec![];
    for (i, id) in phase::ranges::cases() {
        let pairs: Vec<_> = (0..PAIRS)
            .map(|k| [k, k % 2, 100 + i, 200 + i, 300 + i, 400 + i])
            .collect();
        let third: Vec<_> = (0..PAIRS).map(|k| [k, k % 2, 500 + i, 600 + k]).collect();
        base.push(json!([id, 1, pairs]));
        extra.push(json!([
            [id],
            crate::hash(&serde_json::to_vec(&base[i])?),
            third
        ]));
    }
    let (mut base, mut extra) = (Value::Array(base), Value::Array(extra));
    let mut table = Index::default();
    ranges(&mut table, &base, &extra)?;
    let source = json!([["source", [], 2, 3]]);
    for (i, id) in phase::ranges::cases() {
        for (key, a, b) in [("phase_ranges", 100, 200), ("phase_ranges_index", 300, 400)] {
            let get = |k: usize| table.query(&[json!(key), json!(id), json!(k)], Some(&source));
            for k in 0..PAIRS {
                let page = get(k).ok_or("range_pair_missing")?;
                assert_eq!(page[1][4], phase::ranges::refs(i));
                assert_eq!(page[3], json!([k, k % 2, a + i, b + i, 500 + i, 600 + k]));
            }
            assert!(get(PAIRS).is_none());
        }
    }
    extra[1][2][1][1] = 0.into();
    assert!(ranges(&mut Index::default(), &base, &extra).is_err());
    extra[1][2][1][1] = 1.into();
    base[3][2][1][2] = 1.into();
    assert!(ranges(&mut Index::default(), &base, &extra).is_err());
    Ok(())
}

pub(super) fn snapshot(table: &mut Index, c: &Value, i: usize, part: &str) -> Result<()> {
    if let Some(v) = c.get(11) {
        let [cold, accounting] = events::snapshot::stage::paths(i);
        let cols = &v[2][i][1];
        let total = events::snapshot::stage::joined(&c[10][2][i][2], &cols[0])?;
        table.insert(
            "event_stage",
            part,
            cold,
            &total,
            "add_snapshot_vs_144_142_sum_ns_max_peak",
        )?;
        let heap: Vec<Row> = serde_json::from_value(cols[1][2].clone())?;
        let metric = "143_143_142_vs_144_ns_heap_B";
        table.insert("stage_compile", part, accounting, &heap, metric)?;
    }
    if let Some(session) = c.get(12) {
        for entry in events::snapshot::session::series(&c[10], &c[11], session, i)? {
            table.insert(entry.key, part, entry.path, &entry.rows, entry.scope)?;
        }
    }

    Ok(())
}
#[test]
fn session_queries_keep_each_baseline_and_share_only_verified_candidate_points() -> Result<()> {
    let pairs: Vec<_> = (0..PAIRS)
        .map(|i| json!([i, i % 2, [[40, 30], [20, 40], [12, 31]]]))
        .collect();
    let stage: Vec<_> = (0..PAIRS).map(|i| json!([i, i % 2, 18, 20])).collect();
    let heap: Vec<_> = (0..PAIRS)
        .map(|i| json!([i, i % 2, 90, 100, 55, 45]))
        .collect();
    let single: Vec<_> = (0..PAIRS).map(|i| json!([i, i % 2, 10 + i, 10])).collect();
    let mut c = vec![Value::Null; 10];
    c.push(json!([1, 2, [[1, 2, pairs]]]));
    c.push(json!([1, 2, [[1, [stage, [1, 2, heap]]]]]));
    c.push(json!([1, 2, [single], 3]));
    let raw = Value::Array(c);
    let mut table = Index::default();
    snapshot(&mut table, &raw, 0, "train")?;
    let source = json!([["source", [], 2, 3]]);
    for (key, a, b) in [("event_session", 60, 40), ("session_split", 30, 31)] {
        let get = |i: usize| table.query(&[json!(key), json!("train"), json!(i)], Some(&source));
        for i in 0..PAIRS {
            let page = get(i).ok_or("missing")?;
            assert_eq!(page[3], json!([i, i % 2, a, b, 10 + i, 10]));
            assert_eq!(
                page[1][4].as_array().unwrap().last().unwrap(),
                "/ledger/raw/phase/3/12/2/0"
            );
        }
        assert!(get(PAIRS).is_none());
    }
    Ok(())
}
