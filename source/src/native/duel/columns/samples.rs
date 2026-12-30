pub(crate) mod decision;
pub(crate) mod images;
mod packed;
mod source;
use super::{super::phase::events, PAIRS, Result, Row, Value, check, delta, json};
use std::collections::BTreeMap;
pub(crate) fn attach(
    samples: Option<&mut Index>,
    trials: &[crate::plan::Trial],
    raw: &Value,
    ledger: &Value,
    decisions: bool,
) -> Result<()> {
    if samples.is_none() && !decisions {
        return Ok(());
    }
    let mut index = Index::build(raw)?;
    index.3 = images::capture(raw);
    index.bind(trials)?;
    if decisions {
        index.2 = Some(
            decision::ledger::Book::build(&index, ledger, &raw["phase"][3])
                .ok_or("ledger_decision")?,
        )
    }
    if let Some(dst) = samples {
        *dst = index;
    }
    Ok(())
}

struct Series {
    data: packed::Pairs,
    ptr: Value,
    scope: &'static str,
}
#[derive(Default)]
pub(crate) struct Index(
    BTreeMap<&'static str, BTreeMap<String, Series>>,
    std::sync::OnceLock<Option<Box<[Value]>>>,
    Option<Box<decision::ledger::Book>>,
    Option<Box<images::Pack>>,
);
impl Index {
    pub(crate) fn host_recipe(&self) -> Option<[String; 2]> {
        let pins = self.3.as_ref()?;
        Some([hex::encode(pins[0]), hex::encode(pins[1])])
    }

    fn insert(
        &mut self,
        key: &'static str,
        id: &str,
        ptr: impl Into<Value>,
        rows: &[Row],
        scope: &'static str,
    ) -> Result<()> {
        let data = packed::Pairs::build(rows)?;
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
        if let Some(r) = raw.get("cover") {
            use crate::native::duel::cover;
            for (i, id) in cover::CASES.iter().enumerate() {
                table.insert(
                    "replay_cover",
                    id,
                    format!("/ledger/raw/cover/{}/1", i + 1),
                    &cover::pairs(r, i)?,
                    "cold_worker_wtn_max_peak",
                )?;
            }
        }
        if let Some(r) = raw.get("restore") {
            use crate::native::duel::restore;
            for (i, id) in restore::CASES.iter().enumerate() {
                table.insert(
                    "restore",
                    id,
                    format!("/ledger/raw/restore/1/{}/1/{}", i / 2, i % 2),
                    &restore::pairs(r, i)?,
                    "cold_worker_wtn_max_peak",
                )?;
            }
        }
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
                source::snapshot(&mut table, c, i, part)?;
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
                    paths.len() == 1 && paths[0] == series.ptr && series.data.matches(&rows),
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
    pub(crate) fn replicate(
        &self,
        other: &Self,
        table: &str,
        id: &str,
    ) -> Option<[[Row; PAIRS]; 2]> {
        let a = self.get(table, id)?;
        let b = other.get(table, id)?;
        if a.scope != b.scope || a.ptr != b.ptr {
            return None;
        }
        Some([
            decision::measure(self, table, id)?,
            decision::measure(other, table, id)?,
        ])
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
        let start = one.unwrap_or(0);
        let end = one.map_or(PAIRS, |i| i + 1);
        out.reserve(end - start);
        for i in start..end {
            out.push(json!(series.data.at(i)?));
        }
        Some(out)
    }
}

#[cfg(test)]
mod tests;
