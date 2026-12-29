use super::{PAIRS, Path, Result, Row, Value, WARM, check, choice, hash, json, launch};
use crate::native::octets;
use program::Case;
use std::process::Command;
mod access;
pub(crate) mod bindings;
const BINDING_DESIGN: &str = "bac2cbb3c37c8aea580a9c22e8430e9e86075b376e96dc8ac65b151d6db4a85f";
pub(crate) mod delta;
pub(crate) mod group;
pub(crate) mod heap;
pub(crate) mod lookup;
pub(crate) mod optimize;
mod program;
pub(crate) mod resident;
pub(crate) mod restart;
pub(crate) mod samples;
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
    discovery: bool,
) -> impl Iterator<Item = &'static str> {
    crate::plan::catalog()
        .order
        .iter()
        .map(String::as_str)
        .filter(move |v| match crate::plan::catalog().items[*v].family {
            "wtn-zyme#delivery_octets" => true,
            family if uses_positions(family) => positions,
            family if restart::family(family) => continuity,
            family if lookup::family(family) => discovery,
            "wtn-zyme#grant_snapshot" | "wtn-zyme#delivery_index" => access,
            _ => false,
        })
}

mod schema;
pub(super) use schema::{index, points, verify, version};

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
    delta::pages(v, &mut out)?;
    if let Some(ext) = v.get(3) {
        out[0][2]["access"] = ext.clone();
    }
    if let Some(hot) = v.get(4) {
        out.extend(resident::pages(
            hot,
            v[2].as_array().ok_or("resident_base")?,
            (v.get(6).is_some(), v.get(8).is_some(), v.get(9).is_some()),
        )?);
    }
    if let Some(heap) = v.get(5) {
        out.extend(heap::pages(heap, &v[4][1])?);
    }
    if let Some(positions) = v.get(6) {
        out[0][2]["positions"] = positions.clone();
    }
    if let Some(r) = v.get(8) {
        restart::pages(&mut out, r, v.get(9).is_some())?;
    }
    if let Some(s) = v.get(9) {
        lookup::view::pages(&mut out, s)?;
    }
    if v.get(10).is_some() {
        out.extend(optimize::pages(v)?);
    }
    if v.get(11).is_some() {
        out.extend(group::pages(v)?);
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
    check(std::env::var_os("ZYME_LOOKUP").is_some(), "lookup_capture")?;
    let program::Batch {
        original,
        cases,
        extension,
        positions,
        restart,
        discovery,
    } = program::build(&super::path("ZYME")?)?;
    check(
        lookup::design(
            &restart::design(
                &binding_design(
                    &access_design(
                        &design(&original, cases.iter().map(|c| &c.spec))?,
                        &extension,
                    )?,
                    &positions,
                )?,
                &restart,
            )?,
            &discovery,
        )? == lookup::DESIGN,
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
    rows.push(lookup::profile(discovery)?);
    delta::compact(&mut v)?;
    optimize::collect(&cases, &mut v)?;
    v.as_array_mut()
        .ok_or("group_shape")?
        .extend(group::collect(&cases, meter)?);
    v.as_array_mut()
        .ok_or("projection_shape")?
        .push(group::projection::collect(&cases)?);
    Ok(v)
}

pub(in crate::native) fn probe(bin: &Path, args: &[String]) -> Result<Value> {
    let program::Batch {
        original,
        mut cases,
        extension,
        positions,
        restart,
        discovery,
    } = program::build(bin)?;
    let seal = access_design(
        &design(&original, cases.iter().map(|c| &c.spec))?,
        &extension,
    )?;
    let seal = restart::design(&binding_design(&seal, &positions)?, &restart)?;
    let seal = lookup::design(&seal, &discovery)?;
    let mut data = json!({"lookup":discovery,"access":extension,"positions":positions,"restart":restart,"resident":resident::derive(&cases,&seal)?.0,"digest":seal,"steps":cases.len(),"proof":hash(PROOF.1),"original":original["sha256"],"promote":false,"authority":[],"dispatch":false});
    match args {
        [op] if op == "0" => {
            data["scope"] = json!("derive_only");
        }
        [] => {
            data["specs"] = json!(cases.iter().map(|c| &c.spec).collect::<Vec<_>>());
            check(
                seal == lookup::DESIGN && data["resident"] == lookup::RESIDENT,
                "lookup_design",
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
