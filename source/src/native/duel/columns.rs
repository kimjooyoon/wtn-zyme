use super::{PAIRS, Path, Result, Row, Value, WARM, check, choice, hash, json, launch};
use crate::native::octets;
use program::Case;
use std::process::Command;
mod program;

pub(crate) const FILE: &str = "wtn-zyme/source/src/native/duel/columns.rs";
pub(super) const PROOF: (&str, &[u8]) = (
    "proof/ledger/columns.smt2",
    include_bytes!("../../../../proof/ledger/columns.smt2"),
);
const DESIGN: &str = "4a788b185983758a805292671e7c975e1b07db8ec0712f0a961a03bbdada499f";
pub(super) const LIMIT: u64 = 384 << 10;
pub(crate) fn ids() -> impl Iterator<Item = &'static str> {
    crate::plan::catalog()
        .order
        .iter()
        .map(String::as_str)
        .filter(|v| v.starts_with("wtn-zyme#delivery_octets."))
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

pub(super) fn verify(v: &Value, binding: &Value) -> Result<()> {
    let [proof, original, entries] = v.as_array().ok_or("column_receipt")?.as_slice() else {
        return Err("column_header".into());
    };
    let entries = entries.as_array().ok_or("column_entries")?;
    check(
        entries.len() == 90
            && proof == &hash(PROOF.1)
            && original["source"] == binding["pins"][0][1]
            && design(original, entries.iter().map(|v| &v[0]))? == DESIGN,
        "column_design",
    )?;
    let mut seen = std::collections::BTreeSet::new();
    let catalog = crate::plan::catalog();
    for entry in entries {
        let id = entry[0][0].as_str().ok_or("column_identity")?;
        check(
            catalog.items.contains_key(id)
                && seen.insert(id)
                && choice::assess(&points(entry)?).is_some(),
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
        let s = &entry[0];
        let profile = choice::assess(&points(entry)?).ok_or("column_summary")?;
        let key = format!("column/{}", hash(&serde_json::to_vec(s)?));
        let scope = if s[3][1] == 0 {
            "compiler_only"
        } else {
            bound += 1;
            "wtn_replay"
        };
        let pointer = format!("/ledger/raw/columns/2/{i}/1");
        let a = s[5][0].as_u64().ok_or("column_71")?;
        let b = s[5][1].as_u64().ok_or("column_106")?;
        shorter += usize::from(b < a);
        for k in 0..3 {
            total[k] += s[3][k].as_u64().ok_or("column_counts")?;
            total[k + 3] += s[5][k].as_u64().ok_or("column_bytes")?;
        }
        total[6] += a.min(b);
        out.push(json!(["columns",s[0],s,profile,pointer,key,scope,{"promote":false,"dispatch":false,"authority":[]}]));
    }
    out[0] = json!(["columns","summary",{"steps":out.len()-1,"compiler_only":out.len()-1-bound,
        "wtn_bound":bound,"pairs":PAIRS*(out.len()-1),"shorter_106":shorter,
        "fields":["fixture","WTN_OK","WTN_rejected","71_B","106_B","reply_B","min_group_B"],
        "counts":total,"scope":"prepared_71_vs_106","WTN_timed":false,
        "arms":[71,106],"profile":"cold_process_warm_files","dispatch":false,"promote":false,
        "next":["work",["columns","id"]],"spec":["id","op","step","counts","pages","bytes","sha256","observation"]}]);
    Ok(out)
}

fn design<'a>(original: &Value, specs: impl Iterator<Item = &'a Value>) -> Result<String> {
    Ok(hash(&serde_json::to_vec(&(
        "zyme.columns.1",
        hash(PROOF.1),
        original,
        specs.collect::<Vec<_>>(),
    ))?))
}

fn pairs(meter: &Path, root: &Path, case: &Case, limit: usize) -> Result<Vec<Row>> {
    let mut rows = Vec::with_capacity(limit);
    let warm = if limit == PAIRS { WARM } else { 0 };
    for n in 0..limit + warm {
        let first = (n + warm) % 2;
        let mut arms = [[0; 2]; 2];
        for a in [first, 1 - first] {
            let mut cmd = Command::new(meter);
            cmd.arg("3");
            let v = launch::isolated(cmd, root, &case.input[a], case.answer.len())?;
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
        let costs =
            pairs(meter, &dir.0, c, limit).map_err(|e| format!("columns/{}/{e}", c.spec[0]))?;
        measured.push((&c.spec, costs));
    }
    launch::image(&dir.0, b"")?;
    Ok(json!([hash(PROOF.1), original, measured]))
}

pub(super) fn collect(meter: &Path) -> Result<Value> {
    let (original, cases) = program::build(&super::path("ZYME")?)?;
    check(
        design(&original, cases.iter().map(|c| &c.spec))? == DESIGN,
        "column_design",
    )?;
    execute(&original, &cases, meter, PAIRS)
}

pub(in crate::native) fn probe(bin: &Path, args: &[String]) -> Result<Value> {
    let (original, mut cases) = program::build(bin)?;
    let seal = design(&original, cases.iter().map(|c| &c.spec))?;
    let mut data = json!({"digest":seal,"steps":cases.len(),"proof":hash(PROOF.1),"original":original["sha256"],"promote":false,"authority":[],"dispatch":false});
    match args {
        [] => {
            data["specs"] = json!(cases.iter().map(|c| &c.spec).collect::<Vec<_>>());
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

#[test]
fn retained_batches_require_consistent_subjects_order_and_nonzero_resources() -> Result<()> {
    let delivery: Vec<_> = ids().collect();
    assert_eq!(delivery.len(), 10);
    let mut selected = std::collections::BTreeSet::new();
    for (id, _, _, _) in crate::plan::fixtures::column_cases() {
        assert!(crate::plan::catalog().items.contains_key(id));
        selected.insert(id);
    }
    assert_eq!(selected.len(), 90);
    assert!(delivery.iter().all(|k| selected.contains(k)));
    let costs = (0..PAIRS)
        .map(|i| [i, i % 2, 100, 300, 80, 270])
        .collect::<Vec<_>>();
    let mut batch = json!([[], costs]);
    assert_eq!(choice::assess(&points(&batch)?).unwrap()["eligible"], true);
    for (k, value) in [(0, 0), (1, 1), (2, 0), (3, 0), (4, 0), (5, 0)] {
        batch[1][30][k] = json!(value);
        assert!(choice::assess(&points(&batch)?).is_none());
        batch[1][30][k] = json!(costs[30][k]);
    }
    batch[1].as_array_mut().unwrap().pop();
    assert!(points(&batch).is_err());
    let mut bad = json!([hash(PROOF.1),{"source":"bad"},vec![batch;90]]);
    assert!(verify(&bad, &json!({"pins":[["wtn","bad"]]})).is_err());
    bad[2].as_array_mut().unwrap().pop();
    assert!(verify(&bad, &Value::Null).is_err());
    Ok(())
}
