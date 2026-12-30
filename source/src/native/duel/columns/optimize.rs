use super::{Case, Result, Value, check, choice, hash, heap, json, lookup, points};
use crate::plan;
use std::collections::BTreeMap;
mod compiler;
pub(in crate::native) use compiler::emit;
pub(crate) use compiler::{budget, build, compile, sizes, write};

pub(crate) const FILE: &str = "wtn-zyme/source/src/native/duel/columns/optimize.rs";
pub(in crate::native::duel) const PROOF: (&str, &[u8]) = (
    "proof/ledger/optimize.smt2",
    include_bytes!("../../../../../proof/ledger/optimize.smt2"),
);

fn guard(
    s: &Value,
    hot: &Value,
    memory: &Value,
    metrics: Option<&Value>,
    p95: u64,
) -> Result<Option<&'static str>> {
    let Some(m) = metrics else {
        return Ok(Some("unchanged"));
    };
    let id = s[0].as_str().ok_or("opt_id")?;
    let item = plan::catalog().items.get(id).ok_or("opt_step")?;
    let (metric, _, _, unit) = item.check;
    let observed = if metric == "query_p95_us" {
        p95
    } else {
        s[7].as_u64().ok_or("opt_value")?
    };
    let spread = ["baseline", "candidate"]
        .into_iter()
        .flat_map(|a| [&m[a][0][5], &m[a][1][5]])
        .map(|n| n.as_u64().ok_or("opt_spread"))
        .collect::<std::result::Result<Vec<_>, _>>()?;
    let cost = json!([
        id,
        null,
        hot[4][2],
        [metric, observed, unit],
        m["pairs"],
        spread.into_iter().max(),
        [s[4], hot[3][0], m["baseline"][0][0], m["baseline"][1][0], 0],
        [
            s[4],
            hot[3][1],
            m["candidate"][0][4],
            m["candidate"][1][4],
            0
        ]
    ]);
    if let Some(reason) = plan::comparison(&cost, item.check)? {
        return Ok(Some(reason));
    }
    if m["eligible"] != true {
        return Ok(Some("no_resource_gain"));
    }
    let left = memory[0].as_array().ok_or("opt_base")?;
    let right = memory[1].as_array().ok_or("opt_best")?;
    check(left.len() == right.len() && !left.is_empty(), "opt_pages")?;
    for (a, b) in left.iter().zip(right) {
        let [wire, out, peak, held]: [u64; 4] = serde_json::from_value(a.clone())?;
        let [after, reply, used, keep]: [u64; 4] = serde_json::from_value(b.clone())?;
        check(out == reply && after <= wire, "opt_output")?;
        if used > peak {
            return Ok(Some("page_heap"));
        }
        if keep > held {
            return Ok(Some("page_retained"));
        }
    }
    Ok(None)
}

fn decide(v: &Value) -> Result<Vec<Value>> {
    let specs = v[4][1].as_array().ok_or("opt_specs")?;
    let mut measured = BTreeMap::new();
    for entry in v[4][2].as_array().ok_or("opt_measured")? {
        let i = entry[0].as_u64().ok_or("opt_index")? as usize;
        let stats = choice::assess(&points(entry)?).ok_or("opt_stats")?;
        check(measured.insert(i, stats).is_none(), "opt_duplicate")?;
    }
    let p95 = lookup::p95(&v[9])?;
    let mut rows = Vec::with_capacity(specs.len());
    let mut expected = super::ids(true, true, true, true);
    for (i, h) in specs.iter().enumerate() {
        let s = &v[2][i][0];
        let mem = &v[5][1][i];
        let m = measured.remove(&i);
        check(
            h[0].as_str().is_some_and(|id| Some(id) == expected.next())
                && h[0] == s[0]
                && h[1] == s[2]
                && h[4][2] == s[6][2]
                && s[3][1].as_u64().is_some_and(|x| x > 0)
                && (h[2][2] != 0) == m.is_some()
                && (h[3][1].as_u64().ok_or("opt_wire")? < h[3][0].as_u64().ok_or("opt_wire")?)
                    == m.is_some()
                && s[4] == mem[0].as_array().ok_or("opt_page_count")?.len(),
            "opt_scope",
        )?;
        heap::summarize(h, mem)?;
        let why = guard(s, h, mem, m.as_ref(), p95)?;
        let arm = usize::from(why.is_none());
        rows.push(json!([
            "optimize",
            s[0],
            s[2],
            arm,
            why,
            [s[4], h[5]],
            [s[5][0], h[3][arm], h[3][2]],
            [s[6][0], h[4][arm], h[4][2]],
            i
        ]));
    }
    check(
        rows.len() == 90 && expected.next().is_none() && measured.is_empty(),
        "opt_count",
    )?;
    Ok(rows)
}

fn seal(rows: &[Value]) -> Result<Value> {
    Ok(json!([
        hash(PROOF.1),
        hash(&serde_json::to_vec(&("zyme.optimize.1", rows))?)
    ]))
}

pub(super) fn collect(cases: &[Case], v: &mut Value) -> Result<()> {
    let rows = decide(v)?;
    check(cases.len() == rows.len(), "opt_cases")?;
    for (c, r) in cases.iter().zip(&rows) {
        let arm = r[3].as_u64().ok_or("opt_arm")? as usize;
        let output = compiler::build(r, &c.input[0])?;
        check(
            c.spec[0] == r[1]
                && output == c.prepared.input[arm]
                && crate::advance::repeat::execute::verify(r, &output)? == c.answer,
            "opt_program",
        )?;
    }
    let proof = seal(&rows)?;
    v.as_array_mut().ok_or("opt_raw")?.push(proof);
    Ok(())
}

pub(super) fn pages(v: &Value) -> Result<Vec<Value>> {
    let mut rows = decide(v)?;
    check(v[10] == seal(&rows)?, "opt_seal")?;
    let mut winners = Vec::new();
    let mut holds = BTreeMap::new();
    for row in &rows {
        if let Some(reason) = row[4].as_str() {
            *holds.entry(reason.to_owned()).or_insert(0usize) += 1;
        } else {
            winners.push(row[1].clone());
        }
    }
    let info = json!({"verified_programs":rows.len(),"selected":winners.len(),"fallback":holds,
        "arms":[[71,106],[71,106,109]],"fields":["step","arm","hold","pages_repeats","in_code_reply_B_lf","sha256","index0"],
        "scope":"exact_resident_preview","proof":v[10],"pairs":plan::MIN_PAIRS,"spread_max_bp":plan::MAX_SPREAD_BP,
        "WTN_timed":false,"dispatch":false,"promote":false,"authority":[],"retry":false});
    rows.insert(0, json!(["optimize", "summary", info, winners]));
    Ok(rows)
}

pub(crate) fn query(g: &crate::Graph, args: &[Value]) -> Option<Vec<Value>> {
    let target = match args {
        [] => None,
        [id] => Some(id.as_str()?),
        _ => return None,
    };
    if let Some(pair) = &g.replica {
        return pair.decisions("resident", target);
    }
    let rows = g.ledger.as_ref().and_then(Value::as_array);
    let lookup = |op: &str, id: &str| rows?.iter().find(|r| r[0] == op && r[1] == id);
    let Some(summary) = lookup("optimize", "summary") else {
        return Some(vec![json!([
            "hold",
            "unmeasured",
            "optimize",
            g.repos.get("wtn-zyme")
        ])]);
    };
    let source = rows?.first()?;
    if source[0] != "source" {
        return None;
    }
    let mut out = vec![source.clone()];
    let Some(id) = target else {
        out.push(json!(["optimize", summary[2]]));
        out.push(json!(["work", ["optimize", "id"]]));
        for winner in summary[3].as_array()? {
            out.push(json!(["work", ["optimize", winner]]));
        }
        return Some(out);
    };
    if id == "summary" {
        return None;
    }
    let Some(row) = lookup("optimize", id) else {
        let next = g.paired.next("trial", id)?;
        out.push(json!(["hold", "no_resident_scope", id, next]));
        return Some(out);
    };
    let resident = lookup("resident", id)?;
    let pin = &g.review.as_ref()?.digest;
    out.push(row.clone());
    out.push(json!([
        "resident_block",
        resident[5],
        resident[6],
        ["links", resident[5]]
    ]));
    out.push(json!([
        "native",
        [
            13,
            84,
            "dir",
            source[1][0],
            pin,
            source[2],
            id,
            row[6][1],
            row[6][2]
        ],
        "stdin_71_lf",
        "stdout_program_lf",
        ["append", 1, "synthetic_rebuild"],
        ["omit_id_caps", "replay_all"]
    ]));
    out.push(json!(["work", ["heap", id]]));
    out.push(json!(["work", ["resident", id]]));
    if let Some(next) = g.paired.next("resident", id) {
        out.push(next);
    }
    out.push(json!(["scope","exact_preview","arbitrary_rows",["inspect","checked_plan"],{"dispatch":false,"retry":false,"promote":false,"authority":[]}]));
    Some(out)
}

#[cfg(test)]
mod tests;
