use super::*;

pub(in crate::native::duel) fn index(series: &Value, id: &str) -> Option<usize> {
    let mut positions = series[2]
        .as_array()?
        .iter()
        .enumerate()
        .filter_map(|(i, entry)| (entry[0][0] == id).then_some(i));
    let position = positions.next()?;
    positions.next().is_none().then_some(position)
}

pub(in crate::native::duel) fn points(entry: &Value) -> Result<Vec<Row>> {
    check(
        entry.as_array().is_some_and(|a| a.len() == 2),
        "column_size",
    )?;
    delta::decode(&entry[1])
}

pub(in crate::native::duel) fn version(g: &Value, v: &Value) -> Result<()> {
    let raw = &v["raw"];
    let stage = raw["phase"][3].get(11);
    check(
        g["files"].get(super::super::history::join::FILE).is_some()
            == raw["phase"][3].get(13).is_some(),
        "history_join_version",
    )?;
    check(
        g["files"]
            .get(super::super::phase::events::snapshot::session::FILE)
            .is_some()
            == raw["phase"][3].get(12).is_some(),
        "event_session_version",
    )?;
    check(
        g["files"]
            .get(super::super::phase::events::snapshot::stage::FILE)
            .is_some()
            == stage.is_some()
            && stage.is_none_or(|sample| sample[1] == raw["columns"][5][0]),
        "event_stage_version",
    )?;
    check(
        g["files"].get(super::super::phase::source::FILE).is_some()
            == raw["phase"].get(18).is_some(),
        "phase_source_version",
    )?;
    check(
        g["files"]
            .get(super::super::phase::sweep::refresh::FILE)
            .is_some()
            == raw["phase"].get(17).is_some(),
        "phase_refresh_version",
    )?;
    check(
        g["files"]
            .get(super::super::phase::sweep::ingest::FILE)
            .is_some()
            == raw["phase"].get(16).is_some(),
        "phase_ingest_version",
    )?;
    check(
        g["files"]
            .get(super::super::phase::events::matrix::FILE)
            .is_some()
            == raw["phase"][3].get(9).is_some(),
        "event_matrix_version",
    )?;
    check(
        g["files"]
            .get(super::super::phase::events::snapshot::FILE)
            .is_some()
            == raw["phase"][3].get(10).is_some(),
        "event_snapshot_version",
    )?;
    check(
        g["files"].get(super::super::phase::matrix::FILE).is_some()
            == raw["phase"].get(15).is_some(),
        "phase_matrix_version",
    )?;
    delta::version(g, &raw["columns"])?;
    check(
        g["files"]
            .get(super::super::phase::sweep::patch::FILE)
            .is_some()
            == raw["phase"].get(14).is_some(),
        "phase_patch_version",
    )?;
    check(
        g["files"]
            .get(super::super::phase::sweep::minimize::FILE)
            .is_some()
            == raw["phase"].get(13).is_some(),
        "phase_minimize_version",
    )?;
    check(
        g["files"]
            .get(super::super::phase::sweep::lowering::FILE)
            .is_some()
            == raw["phase"].get(12).is_some(),
        "phase_lowering_version",
    )?;
    check(
        g["files"]
            .get(super::super::phase::sweep::cursor::FILE)
            .is_some()
            == raw["phase"].get(11).is_some(),
        "phase_cursor_version",
    )?;
    check(
        g["files"]
            .get(super::super::phase::sweep::program::FILE)
            .is_some()
            == raw["phase"].get(10).is_some(),
        "phase_program_version",
    )?;
    check(
        g["files"]
            .get(super::super::phase::sweep::batch::FILE)
            .is_some()
            == raw["phase"].get(9).is_some(),
        "phase_batch_version",
    )?;
    check(
        g["files"].get(super::super::phase::sweep::FILE).is_some() == raw["phase"].get(8).is_some(),
        "phase_sweep_version",
    )?;
    check(
        g["files"].get(super::super::phase::sweep::WINDOW).is_some()
            == raw["phase"].get(8).and_then(|v| v[0].get(8)).is_some(),
        "phase_window_version",
    )?;
    check(
        g["files"].get(super::super::phase::reduce::FILE).is_some()
            == raw["phase"].get(7).is_some(),
        "phase_reduce_version",
    )?;
    check(
        g["files"].get(super::super::phase::wire::FILE).is_some() == raw["phase"].get(6).is_some(),
        "phase_wire_version",
    )?;
    check(
        g["files"].get(super::super::phase::pack::FILE).is_some() == raw["phase"].get(5).is_some(),
        "phase_pack_version",
    )?;
    check(
        g["files"].get(super::super::phase::layout::FILE).is_some()
            == raw["phase"].get(4).is_some(),
        "phase_layout_version",
    )?;
    check(
        g["files"].get(super::super::phase::FILE).is_some() == raw.get("phase").is_some(),
        "phase_version",
    )?;
    check(
        g["files"].get(super::super::phase::commit::FILE).is_some()
            == raw["phase"].get(2).is_some(),
        "phase_commit_version",
    )?;
    check(
        g["files"].get(super::super::phase::events::FILE).is_some()
            == raw["phase"].get(3).is_some(),
        "event_commit_version",
    )?;
    check(
        g["files"]
            .get(super::super::phase::events::recovery::FILE)
            .is_some()
            == raw["phase"][3].get(3).is_some(),
        "event_recovery_version",
    )?;
    check(
        g["files"]
            .get(super::super::phase::events::recovery::history::FILE)
            .is_some()
            == raw["phase"][3].get(4).is_some(),
        "event_history_version",
    )?;
    check(
        g["files"]
            .get(super::super::phase::events::recovery::history::PICK_FILE)
            .is_some()
            == raw["phase"][3].get(5).is_some(),
        "event_pick_version",
    )?;
    check(
        g["files"]
            .get(super::super::phase::events::windows::FILE)
            .is_some()
            == raw["phase"][3].get(6).is_some(),
        "event_windows_version",
    )?;
    check(
        g["files"]
            .get(super::super::history::resume::FILE)
            .is_some()
            == raw["phase"][3].get(7).is_some(),
        "event_resume_version",
    )?;
    check(
        g["files"]
            .get(super::super::phase::events::program::FILE)
            .is_some()
            == raw["phase"][3].get(8).is_some(),
        "event_program_version",
    )?;
    if let Some(w) = raw["columns"].get(9) {
        let pins = &w[0]["reference"]["pins"];
        check(
            pins[0].is_string()
                && pins[0] == g["repo"]["formal"][0]
                && pins[1].is_string()
                && pins[1] == g["repo"]["wtn"][0],
            "lookup_revision",
        )?;
    }
    let record = raw["scale"][0].get(2);
    check(
        g["files"].get(lookup::cache::FILE).is_some() == record.is_some(),
        "index_version",
    )?;
    if let Some(entry) = record {
        check(
            entry[0][0] == g["repo"]["formal"][0]
                && entry[0][1] == g["repo"]["wtn"][0]
                && entry[0][4] == v["platform"],
            "index_binding",
        )?;
    }
    if !raw["scale"][0].is_null() {
        check(
            raw["scale"][0][1].get(4).is_some() == raw["phase"][3].get(12).is_some(),
            "session_build",
        )?;
        check(
            raw["scale"][0][1].get(3).is_some() == raw["columns"].get(5).is_some(),
            "heap_build",
        )?;
    }
    if let Some(h) = raw["columns"].get(5) {
        check(h[0] != raw["meter"][1], "heap_separate")?;
    }
    for (file, pos, key) in [
        (ACCESS_FILE, 3, "retained_version"),
        (resident::FILE, 4, "resident_version"),
        (heap::FILE, 5, "heap_version"),
        (bindings::FILE, 6, "position_version"),
        (schedule::FILE, 7, "screen_version"),
        (restart::FILE, 8, "restart_version"),
        (lookup::FILE, 9, "lookup_version"),
        (optimize::FILE, 10, "optimizer_version"),
        (group::FILE, 11, "preview_group_version"),
        (group::window::FILE, 12, "preview_window_version"),
        (group::projection::FILE, 13, "preview_rows_version"),
    ] {
        check(
            g["files"].get(file).is_some() == v["raw"]["columns"].get(pos).is_some(),
            key,
        )?;
    }
    Ok(())
}

pub(in crate::native::duel) fn verify(v: &Value, binding: &Value) -> Result<()> {
    let [proof, original, entries, extra @ ..] = v.as_array().ok_or("column_receipt")?.as_slice()
    else {
        return Err("column_header".into());
    };
    let entries = entries.as_array().ok_or("column_entries")?;
    let base = design(original, entries.iter().map(|v| &v[0]))?;
    let valid = match extra {
        [] => base == DESIGN,
        [ext] => access_design(&base, ext)? == ACCESS_DESIGN,
        [ext, hot, more @ ..] if more.len() <= 9 => {
            let positions = more.get(1);
            let restart = more.get(3);
            resident::pages(
                hot,
                entries,
                (
                    positions.is_some(),
                    restart.is_some(),
                    more.get(4).is_some(),
                ),
            )?;
            if let Some(h) = more.first() {
                heap::pages(h, &hot[1])?;
            }
            let key = access_design(&base, ext)?;
            if let Some(p) = positions {
                let k = binding_design(&key, p)?;
                if let Some(r) = restart {
                    let base = restart::design(&k, r)?;
                    if let Some(graph) = more.get(4) {
                        lookup::p95(graph)?;
                        lookup::design(&base, &graph[0])? == lookup::DESIGN
                    } else {
                        base == restart::DESIGN
                    }
                } else {
                    k == BINDING_DESIGN
                }
            } else {
                key == ACCESS_DESIGN
            }
        }
        _ => false,
    };
    check(
        entries.len() == 90
            && proof == &hash(PROOF.1)
            && original["source"] == binding["pins"][0][1]
            && valid,
        "column_design",
    )?;
    let planned = v.get(7).is_some();
    if planned {
        schedule::verify(v, entries)?;
    }
    if v.get(10).is_some() {
        optimize::pages(v)?;
    }
    if v.get(11).is_some() {
        group::pages(v)?;
    }
    let mut seen = std::collections::BTreeSet::new();
    let catalog = crate::plan::catalog();
    for entry in entries {
        let id = entry[0][0].as_str().ok_or("column_identity")?;
        check(
            catalog.items.contains_key(id)
                && seen.insert(id)
                && (planned || choice::assess(&points(entry)?).is_some()),
            "column_observation",
        )?;
    }
    Ok(())
}
