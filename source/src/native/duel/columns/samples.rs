mod source;
use super::{super::phase::events, PAIRS, Result, Row, Value, check, delta, json};
use std::collections::BTreeMap;
struct Series {
    data: Box<[u8]>,
    ptr: Value,
    scope: &'static str,
}
#[derive(Default)]
pub(crate) struct Index(BTreeMap<&'static str, BTreeMap<String, Series>>);
impl Index {
    fn insert(
        &mut self,
        key: &'static str,
        id: &str,
        ptr: impl Into<Value>,
        rows: &[Row],
        scope: &'static str,
    ) -> Result<()> {
        let data = serde_json::to_vec(&delta::encode(rows)?)?.into_boxed_slice();
        let ptr = ptr.into();
        let entry = Series { data, ptr, scope };
        let series = self.0.entry(key).or_default();
        check(
            series.insert(id.into(), entry).is_none(),
            "sample_duplicate",
        )
    }

    pub(crate) fn build(raw: &Value) -> Result<Self> {
        let (mut table, v) = (Self::default(), &raw["columns"]);
        for (key, group, scope) in [
            ("columns", "/2", "cold_process"),
            ("resident", "/4/2", "resident_block"),
        ] {
            let Some(list) = v.pointer(group) else {
                continue;
            };
            for (i, entry) in list.as_array().ok_or("sample_entries")?.iter().enumerate() {
                if key == "columns" && entry[1].as_array().is_some_and(|r| r.len() == 1) {
                    continue;
                }
                let id = if key == "columns" {
                    &entry[0][0]
                } else {
                    let index = usize::try_from(entry[0].as_u64().ok_or("sample_index")?)?;
                    &v[4][1][index][0]
                };
                table.insert(
                    key,
                    id.as_str().ok_or("sample_id")?,
                    format!("/ledger/raw/columns{group}/{i}/1"),
                    &super::points(entry)?,
                    scope,
                )?;
            }
        }
        if let Some(groups) = v[11][2].as_array() {
            for (i, e) in groups.iter().enumerate() {
                if !e[2].is_null() {
                    table.insert(
                        "preview_group",
                        e[0][0].as_str().ok_or("group_name")?,
                        format!("/ledger/raw/columns/11/2/{i}/2"),
                        &delta::decode(&e[2])?,
                        "resident_shortest_pages_vs_group_block",
                    )?;
                    if let Some(w) = v.get(12) {
                        let rows = super::group::window::paired(&w[2][i][2], &e[2])?;
                        table.insert(
                            "preview_window",
                            e[0][0].as_str().ok_or("window_name")?,
                            json!([
                                format!("/ledger/raw/columns/12/2/{i}/2"),
                                format!("/ledger/raw/columns/11/2/{i}/2")
                            ]),
                            &rows,
                            "resident_same_118_retained_vs_window",
                        )?;
                    }
                }
            }
        }
        let p = &raw["phase"];
        source::add(&mut table, p)?;
        for (i, part) in ["train", "holdout"].into_iter().enumerate() {
            for (slot, arm, key, scope) in [
                (8, 2, "phase_sweep", "wtn_snapshot_vs_sweep_126"),
                (9, 2, "phase_batch", "wtn_snapshot_vs_batch_127"),
                (10, 2, "phase_program", "wtn_snapshot_vs_program_130"),
                (12, 2, "phase_lowering", "compiler_130_vs_132_ns_heap_B"),
                (13, 2, "phase_minimize", "compiler_130_vs_min_130_ns_heap_B"),
                (13, 4, "phase_pipeline", "compiler_130_vs_min_132_ns_heap_B"),
                (14, 2, "phase_patch", "rebind_133_132_vs_134_132_ns_heap_B"),
                (15, 2, "phase_matrix", "wtn_mcp_phases_vs_135_ns_rss_B"),
                (16, 2, "phase_ingest", "same_stdin_138_ns_rss_B"),
                (17, 2, "phase_refresh", "selected_rebind_vs_139_ns_heap_B"),
            ] {
                if let Some(value) = p.get(slot) {
                    let rows: Vec<Row> = serde_json::from_value(value[1][i][arm].clone())?;
                    table.insert(
                        key,
                        part,
                        format!("/ledger/raw/phase/{slot}/1/{i}/{arm}"),
                        &rows,
                        scope,
                    )?;
                }
            }
            if let Some(r) = p.get(7) {
                let points = super::super::phase::reduce::rows(&p[1][i], &r[1][i])?;
                let ptr = json!([
                    format!("/ledger/raw/phase/1/{i}/2"),
                    format!("/ledger/raw/phase/7/1/{i}/2")
                ]);
                table.insert(
                    "phase_reduce",
                    part,
                    ptr.clone(),
                    &points[0],
                    "wtn_snapshot_vs_indexed_125",
                )?;
                table.insert(
                    "phase_index",
                    part,
                    ptr,
                    &points[1],
                    "same_frame_112_vs_125",
                )?;
            }
            if p.get(5).is_some() {
                let rows: Vec<Row> = serde_json::from_value(p[1][i][2].clone())?;
                table.insert(
                    "phase_pack",
                    part,
                    format!("/ledger/raw/phase/1/{i}/2"),
                    &rows,
                    "snapshot_cold_process",
                )?;
            }
            if let Some(c) = p.get(3) {
                let scope = "add_snapshot_sum_ns_max_peak";
                for (label, key, suffix, scope) in [
                    (Some(c), "event_commit", "", scope),
                    (c.get(6), "event_windows", "/6", scope),
                    (c.get(8), "event_program", "/8", scope),
                    (c.get(9), "event_matrix", "/9", "add_mcp_sum_ns_max_peak"),
                    (c.get(10), "event_snapshot", "/10", scope),
                ] {
                    let Some(v) = label else { continue };
                    table.insert(
                        key,
                        part,
                        format!("/ledger/raw/phase/3{suffix}/2/{i}/2"),
                        &events::aggregate(&v[2][i][2])?,
                        scope,
                    )?;
                }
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
                for (slot, name) in events::recovery::history::slots() {
                    let Some(h) = c.get(slot) else { continue };
                    let id = h[2][i][0].as_u64().ok_or("history_part")? as usize;
                    let count = h[1][id][0][4][0].as_u64().ok_or("history_arity")? as usize;
                    let rows = events::recovery::history::aggregate(&h[2][i][1], count)?;
                    table.insert(
                        name,
                        part,
                        format!("/ledger/raw/phase/3/{slot}/2/{i}/1"),
                        &rows,
                        "wtn_prefix_snapshots_sum_ns_max_peak_vs_final_file",
                    )?;
                }
                if let Some(r) = c.get(3) {
                    let rows: Vec<Row> = serde_json::from_value(r[2][i][1].clone())?;
                    table.insert(
                        "event_recovery",
                        part,
                        format!("/ledger/raw/phase/3/3/2/{i}/1"),
                        &rows,
                        "individual_sum_ns_max_peak_vs_joined",
                    )?;
                }
            }
            if let Some(c) = p.get(4) {
                let rows: Vec<Row> = serde_json::from_value(c[3][i].clone())?;
                table.insert(
                    "phase_layout",
                    part,
                    format!("/ledger/raw/phase/4/3/{i}"),
                    &rows,
                    "snapshot_cold_process",
                )?;
            }
        }
        Ok(table)
    }

    pub(crate) fn bind(&mut self, trials: &[crate::plan::Trial]) -> Result<()> {
        for t in trials {
            let id = t.batch[0].as_str().ok_or("sample_target")?;
            let Some(spread) = t.detail.get("spread") else {
                continue;
            };
            let paths = spread[1][0].as_array().ok_or("sample_pointers")?;
            let rows = t.batch[7]
                .as_array()
                .ok_or("sample_pairs")?
                .iter()
                .map(|r| {
                    let n = |v: &Value| v.as_u64().ok_or("sample_cost");
                    Ok([
                        n(&r[0])?,
                        n(&r[1])?,
                        n(&r[3][2])?,
                        n(&r[3][3])?,
                        n(&r[4][2])?,
                        n(&r[4][3])?,
                    ])
                })
                .collect::<Result<Vec<Row>>>()?;
            if let Some(series) = self.get("columns", id) {
                check(
                    paths.len() == 1
                        && paths[0] == series.ptr
                        && delta::decode(&serde_json::from_slice(&series.data)?)? == rows,
                    "sample_binding",
                )?;
                continue;
            }
            let (ptr, scope) = match paths.as_slice() {
                [p] if p.is_string() => (p.clone(), "cold_process_max_worker_or_host"),
                [_, _] if id == super::super::GATHER_ID => {
                    (spread[1][0].clone(), "two_heads_sum_ns_max_peak")
                }
                _ => return Err("sample_pointer_count".into()),
            };
            self.insert("trial", id, ptr, &rows, scope)?;
        }
        Ok(())
    }

    fn get(&self, table: &str, id: &str) -> Option<&Series> {
        if table == "trial"
            && let Some(s) = self.0.get("columns").and_then(|m| m.get(id))
        {
            return Some(s);
        }
        self.0.get(table)?.get(id)
    }

    pub(crate) fn next(&self, table: &str, id: &str) -> Option<Value> {
        self.get(table, id)?;
        Some(json!(["work", ["pairs", table, id]]))
    }

    pub(crate) fn query(&self, args: &[Value], ledger: Option<&Value>) -> Option<Vec<Value>> {
        let [table, id, tail @ ..] = args else {
            return None;
        };
        let series = self.get(table.as_str()?, id.as_str()?)?;
        let source = ledger?.as_array()?.first()?;
        if source[0] != "source" {
            return None;
        }
        let one = match tail {
            [] => None,
            [i] => Some(usize::try_from(i.as_u64()?).ok().filter(|x| *x < PAIRS)?),
            _ => return None,
        };
        let rows = delta::decode(&serde_json::from_slice(&series.data).ok()?).ok()?;
        let mut out = vec![
            json!(["source", source[1], source[2], source[3]]),
            json!(["pairs", table, id, series.scope, series.ptr, PAIRS]),
            json!([
                "index",
                "candidate_first",
                "baseline_ns",
                "baseline_peak_B",
                "candidate_ns",
                "candidate_peak_B"
            ]),
        ];
        for (i, row) in rows.iter().enumerate() {
            if one.is_none_or(|j| j == i) {
                out.push(json!(row));
            }
        }
        Some(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trial_path_is_an_alias_only_when_the_costs_and_source_match() -> Result<()> {
        let rows: Vec<Row> = (0..31)
            .map(|i| [i, i % 2, 200 + i, 2048, 80, 256])
            .collect();
        let pair: Vec<_> = rows
            .iter()
            .map(|[i, o, a, b, c, d]| json!([i, o, 0, [1, 1, a, b, 0], [1, 1, c, d, 0]]))
            .collect();
        let trial = |id: &str, path: &str| crate::plan::Trial {
            batch: json!([id, 0, 0, 0, 0, 0, 0, pair]),
            detail: json!({"spread":[300,[[path]],[]]}),
            blocked: vec![],
        };
        let mut index = Index::default();
        index.insert(
            "columns",
            "a",
            "/ledger/raw/columns/2/1/1",
            &rows,
            "cold_process",
        )?;
        let mut wrong = trial("a", "/ledger/raw/columns/2/1/1");
        wrong.batch[7][6][3][2] = json!(211);
        assert!(index.bind(&[wrong]).is_err());
        assert!(
            index
                .bind(&[trial("a", "/ledger/raw/columns/2/0/1")])
                .is_err()
        );
        index.bind(&[
            trial("a", "/ledger/raw/columns/2/1/1"),
            trial("b", "/ledger/raw/paired/2"),
        ])?;
        let head = json!([["source", ["hash", 17, 1], "arm64_linux", "ledger"]]);
        for (id, path) in [
            ("a", "/ledger/raw/columns/2/1/1"),
            ("b", "/ledger/raw/paired/2"),
        ] {
            let q = json!(["trial", id, 12]);
            let answer = index.query(q.as_array().unwrap(), Some(&head)).unwrap();
            assert_eq!(answer[1][4], path);
            assert_eq!(answer[3], json!(rows[12]));
        }
        Ok(())
    }

    #[test]
    fn identities_bind_to_their_own_record_even_when_orders_differ() {
        let left: Vec<_> = (0..31u64)
            .map(|i| [i, i % 2, 201 + i, 4096, 311 + i, 8192])
            .collect();
        let mut right = left.clone();
        right[30][5] = 8191;
        let cold = delta::encode(&left).unwrap();
        let resident = delta::encode(&right).unwrap();
        let raw = json!({"columns":[0,0,[[["x"],cold],[["held"],[[0,0,1,2,3,4]]]],0,
            [null,[["z"],["x"]],[[1,resident],[0,left]]]]});
        let index = Index::build(&raw).unwrap();
        let head = json!([["source", ["hash", 17, 1], "arm64_linux", "ledger"]]);
        let ask = |v: Value| index.query(v.as_array().unwrap(), Some(&head));
        let full = ask(json!(["columns", "x"])).unwrap();
        assert_eq!(full.len(), 34);
        assert_eq!(full[33], json!(left[30]));
        let one = ask(json!(["resident", "x", 30])).unwrap();
        assert_eq!(one[3], json!(right[30]));
        assert_eq!(one[1][4], "/ledger/raw/columns/4/2/0/1");
        assert_eq!(one[0], head[0]);
        assert!(
            index
                .query(json!(["columns", "x"]).as_array().unwrap(), None)
                .is_none()
        );
        for k in [
            json!(["columns", "held"]),
            json!(["columns", "z"]),
            json!(["columns", "x", -1]),
            json!(["columns", "x", 31]),
            json!(["columns", "x", "1"]),
            json!(["resident", "x", 0, 1]),
        ] {
            assert!(ask(k).is_none());
        }
        let mut dup = raw;
        dup["columns"][4][1][0][0] = json!("x");
        assert!(Index::build(&dup).is_err());
    }
}
