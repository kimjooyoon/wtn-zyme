use super::super::super::phase;
use super::*;
pub(super) fn add(table: &mut Index, p: &Value) -> Result<()> {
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
