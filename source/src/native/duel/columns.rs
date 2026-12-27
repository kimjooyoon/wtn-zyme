use super::{PAIRS, Path, Result, Row, Value, WARM, check, choice, hash, json, launch};
use crate::native::octets;
use program::Case;
use std::process::Command;
mod access;
pub(crate) mod bindings;
const BINDING_DESIGN: &str = "bac2cbb3c37c8aea580a9c22e8430e9e86075b376e96dc8ac65b151d6db4a85f";
pub(crate) mod heap;
mod program;
pub(crate) mod resident;
pub(crate) mod restart;
pub(crate) mod schedule;
pub(crate) const ACCESS_FILE: &str = "wtn-zyme/source/src/native/duel/columns/access.rs";
pub(super) const ACCESS_PROOF: (&str, &[u8]) = (
    "proof/ledger/retained_page.smt2",
    include_bytes!("../../../../proof/ledger/retained_page.smt2"),
);
const ACCESS_DESIGN: &str = "383cc9be37863dd8dc2337df8e59bf2f0006a04895a7aa3ffaa3353efb1d9366";

pub(crate) const FILE: &str = "wtn-zyme/source/src/native/duel/columns.rs";
pub(super) const PROOF: (&str, &[u8]) = (
    "proof/ledger/columns.smt2",
    include_bytes!("../../../../proof/ledger/columns.smt2"),
);
const DESIGN: &str = "4a788b185983758a805292671e7c975e1b07db8ec0712f0a961a03bbdada499f";
pub(super) const LIMIT: u64 = 384 << 10;
pub(super) fn uses_positions(family: &str) -> bool {
    matches!(
        family,
        "wtn-zyme#evidence_recheck" | "wtn-zyme#consumption_check"
    )
}
pub(crate) fn ids(
    access: bool,
    positions: bool,
    continuity: bool,
) -> impl Iterator<Item = &'static str> {
    crate::plan::catalog()
        .order
        .iter()
        .map(String::as_str)
        .filter(move |v| match crate::plan::catalog().items[*v].family {
            "wtn-zyme#delivery_octets" => true,
            family if uses_positions(family) => positions,
            family if restart::family(family) => continuity,
            "wtn-zyme#grant_snapshot" | "wtn-zyme#delivery_index" => access,
            _ => false,
        })
}

pub(super) fn index(series: &Value, id: &str) -> Option<usize> {
    let mut positions = series[2]
        .as_array()?
        .iter()
        .enumerate()
        .filter_map(|(i, entry)| (entry[0][0] == id).then_some(i));
    let position = positions.next()?;
    positions.next().is_none().then_some(position)
}

pub(super) fn points(entry: &Value) -> Result<Vec<Row>> {
    check(
        entry.as_array().is_some_and(|a| a.len() == 2)
            && entry[1].as_array().is_some_and(|a| a.len() == PAIRS),
        "column_size",
    )?;
    Ok(serde_json::from_value(entry[1].clone())?)
}

pub(super) fn version(g: &Value, v: &Value) -> Result<()> {
    let raw = &v["raw"];
    if !raw["scale"][0].is_null() {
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
    ] {
        check(
            g["files"].get(file).is_some() == v["raw"]["columns"].get(pos).is_some(),
            key,
        )?;
    }
    Ok(())
}

pub(super) fn verify(v: &Value, binding: &Value) -> Result<()> {
    let [proof, original, entries, extra @ ..] = v.as_array().ok_or("column_receipt")?.as_slice()
    else {
        return Err("column_header".into());
    };
    let entries = entries.as_array().ok_or("column_entries")?;
    let base = design(original, entries.iter().map(|v| &v[0]))?;
    let valid = match extra {
        [] => base == DESIGN,
        [ext] => access_design(&base, ext)? == ACCESS_DESIGN,
        [ext, hot, more @ ..] if more.len() <= 4 => {
            let positions = more.get(1);
            let restart = more.get(3);
            resident::pages(hot, entries, (positions.is_some(), restart.is_some()))?;
            if let Some(h) = more.first() {
                heap::pages(h, &hot[1])?;
            }
            let key = access_design(&base, ext)?;
            if let Some(p) = positions {
                let k = binding_design(&key, p)?;
                if let Some(r) = restart {
                    restart::design(&k, r)? == restart::DESIGN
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

pub(super) fn pages(v: &Value) -> Result<Vec<Value>> {
    let mut out = vec![Value::Null];
    let mut total = [0u64; 7];
    let mut shorter = 0;
    let mut bound = 0usize;
    for (i, entry) in v[2].as_array().ok_or("column_entries")?.iter().enumerate() {
        let s = &schedule::spec(v, i);
        let profiled = v[7][1][i][1].is_null();
        let profile = if profiled {
            choice::assess(&points(entry)?).ok_or("column_summary")?
        } else {
            Value::Null
        };
        let route = &v[7][1][i];
        let key = if v.get(7).is_some() {
            format!(
                "column/{}",
                hash(&serde_json::to_vec(&("zyme.screen.1", s, route, &v[7][0]))?)
            )
        } else {
            format!("column/{}", hash(&serde_json::to_vec(s)?))
        };
        let class = restart::source(s[0].as_str().ok_or("column_id")?, s[3][1] != 0);
        bound += usize::from(class != 0);
        let scope = restart::SOURCES[class];
        let pointer = format!("/ledger/raw/columns/2/{i}/1");
        let a = s[5][0].as_u64().ok_or("column_71")?;
        let b = s[5][1].as_u64().ok_or("column_106")?;
        shorter += usize::from(b < a);
        for k in 0..3 {
            total[k] += s[3][k].as_u64().ok_or("column_counts")?;
            total[k + 3] += s[5][k].as_u64().ok_or("column_bytes")?;
        }
        total[6] += a.min(b);
        let mut row = vec![
            json!("columns"),
            s[0].clone(),
            s.clone(),
            profile,
            json!(pointer),
            json!(key),
            json!(scope),
            json!({"promote":false,"dispatch":false,"authority":[]}),
        ];
        if v.get(7).is_some() {
            row.push(route.clone());
            if !profiled {
                row.push(json!(["validation_only", entry[1][0]]));
            }
        }
        out.push(Value::Array(row));
    }
    out[0] = json!(["columns","summary",{"steps":out.len()-1,"compiler_only":out.len()-1-bound,
        "wtn_bound":bound,"pairs":PAIRS*(out.len()-1),"shorter_106":shorter,
        "fields":["fixture","WTN_OK","WTN_rejected","71_B","106_B","reply_B","min_group_B"],
        "counts":total,"scope":"prepared_71_vs_106","WTN_timed":false,
        "arms":[71,106],"profile":"cold_process_warm_files","dispatch":false,"promote":false,
        "next":["work",["columns","id"]],"spec":["id","op","step","counts","pages","bytes","sha256","observation"]}]);
    if let Some(plan) = v.get(7) {
        let s = schedule::summary(plan)?;
        let meta = &mut out[0][2];
        meta["scope"] = json!("prepared_71_vs_selected");
        meta["arms"] = json!([71, [106, 110]]);
        meta["pairs"] = s["pairs"].clone();
        meta["fields"][4] = json!("selected_B");
        let n = meta
            .as_object_mut()
            .ok_or("column_meta")?
            .remove("shorter_106");
        meta["shorter_selected"] = json!(n);
        meta["screen"] = s;
    }
    if let Some(ext) = v.get(3) {
        out[0][2]["access"] = ext.clone();
    }
    if let Some(hot) = v.get(4) {
        out.extend(resident::pages(
            hot,
            v[2].as_array().ok_or("resident_base")?,
            (v.get(6).is_some(), v.get(8).is_some()),
        )?);
    }
    if let Some(heap) = v.get(5) {
        out.extend(heap::pages(heap, &v[4][1])?);
    }
    if let Some(positions) = v.get(6) {
        out[0][2]["positions"] = positions.clone();
    }
    if let Some(r) = v.get(8) {
        restart::pages(&mut out, r)?;
    }
    Ok(out)
}

fn binding_design(base: &str, positions: &Value) -> Result<String> {
    check(
        positions["proof"] == hash(bindings::PROOF.1),
        "position_proof",
    )?;
    Ok(hash(&serde_json::to_vec(&(
        "zyme.columns.3",
        base,
        positions,
    ))?))
}

fn access_design(base: &str, ext: &Value) -> Result<String> {
    check(ext["proof"] == hash(ACCESS_PROOF.1), "access_proof")?;
    Ok(hash(&serde_json::to_vec(&("zyme.columns.2", base, ext))?))
}

fn design<'a>(original: &Value, specs: impl Iterator<Item = &'a Value>) -> Result<String> {
    Ok(hash(&serde_json::to_vec(&(
        "zyme.columns.1",
        hash(PROOF.1),
        original,
        specs.collect::<Vec<_>>(),
    ))?))
}

fn pairs(meter: &Path, root: &Path, case: &Case, limit: usize, indexed: bool) -> Result<Vec<Row>> {
    let mut rows = Vec::with_capacity(limit);
    let warm = if limit == PAIRS { WARM } else { 0 };
    for n in 0..limit + warm {
        let first = (n + warm) % 2;
        let mut arms = [[0; 2]; 2];
        for a in [first, 1 - first] {
            let mut cmd = Command::new(meter);
            cmd.arg("3");
            let data = if indexed && a == 1 {
                &case.prepared.input[1]
            } else {
                &case.input[a]
            };
            let v = launch::isolated(cmd, root, data, case.answer.len())?;
            check(
                v.stdout == case.answer && !v.costs.contains(&0),
                "column_output",
            )?;
            arms[a] = v.costs;
        }
        if n >= warm {
            let [[a, b], [c, d]] = arms;
            rows.push([(n - warm) as u64, first as u64, a, b, c, d])
        }
    }
    Ok(rows)
}

fn execute(original: &Value, cases: &[Case], meter: &Path, limit: usize) -> Result<Value> {
    let dir = launch::fresh(b"")?;
    let mut measured = Vec::new();
    for c in cases {
        let costs = pairs(meter, &dir.0, c, limit, false)
            .map_err(|e| format!("columns/{}/{e}", c.spec[0]))?;
        measured.push((&c.spec, costs));
    }
    launch::image(&dir.0, b"")?;
    Ok(json!([hash(PROOF.1), original, measured]))
}

pub(super) fn collect(meter: &Path) -> Result<Value> {
    let program::Batch {
        original,
        cases,
        extension,
        positions,
        restart,
    } = program::build(&super::path("ZYME")?)?;
    check(
        restart::design(
            &binding_design(
                &access_design(
                    &design(&original, cases.iter().map(|c| &c.spec))?,
                    &extension,
                )?,
                &positions,
            )?,
            &restart,
        )? == restart::DESIGN,
        "column_design",
    )?;
    let (measured, plan) = schedule::measure(&cases, meter)?;
    let mut v = json!([hash(PROOF.1), original, measured]);
    let rows = v.as_array_mut().ok_or("access_shape")?;
    rows.push(extension);
    rows.push(resident::collect(&cases, meter)?);
    rows.push(heap::collect(&cases)?);
    rows.push(positions);
    rows.push(plan);
    rows.push(restart);
    Ok(v)
}

pub(in crate::native) fn probe(bin: &Path, args: &[String]) -> Result<Value> {
    let program::Batch {
        original,
        mut cases,
        extension,
        positions,
        restart,
    } = program::build(bin)?;
    let seal = access_design(
        &design(&original, cases.iter().map(|c| &c.spec))?,
        &extension,
    )?;
    let seal = restart::design(&binding_design(&seal, &positions)?, &restart)?;
    let mut data = json!({"access":extension,"positions":positions,"restart":restart,"resident":resident::derive(&cases,&seal)?.0,"digest":seal,"steps":cases.len(),"proof":hash(PROOF.1),"original":original["sha256"],"promote":false,"authority":[],"dispatch":false});
    match args {
        [op] if op == "0" => {
            data["scope"] = json!("derive_only");
        }
        [] => {
            data["specs"] = json!(cases.iter().map(|c| &c.spec).collect::<Vec<_>>());
            check(
                seal == restart::DESIGN && data["resident"] == restart::RESIDENT,
                "restart_design",
            )?;
            data["plan"] = schedule::plan(&cases)?;
            data["screen"] = schedule::summary(&data["plan"])?;
        }
        [mode] => {
            let code = mode.parse::<u16>()?;
            if code != 1 {
                cases.retain(|v| v.spec[2] == code);
            }
            check(!cases.is_empty(), "column_code")?;
            let n = if code == 1 { 1 } else { PAIRS };
            data["pairs"] = n.into();
            data["series"] = execute(&original, &cases, &super::path("ZYME_METER")?, n)?[2].take();
        }
        _ => return Err("column_args".into()),
    }
    Ok(data)
}

#[cfg(test)]
mod tests;
