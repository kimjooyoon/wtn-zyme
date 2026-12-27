use super::{Case, PAIRS, Path, Result, Value, check, choice, hash, json, launch, resident};
use crate::plan::screen;

pub(crate) const FILE: &str = "wtn-zyme/source/src/native/duel/columns/schedule.rs";
pub(in crate::native::duel) const PROOF: (&str, &[u8]) = (
    "proof/ledger/screen.smt2",
    include_bytes!("../../../../../proof/ledger/screen.smt2"),
);

fn pick(s: &Value, indexed: &Value) -> Result<Value> {
    let id = s[0].as_str().ok_or("screen_id")?;
    check(
        crate::plan::catalog().items.contains_key(id)
            && s[0] == indexed[0]
            && s[6][2] == indexed[4][2],
        "screen_match",
    )?;
    let pages = s[4].as_u64().ok_or("screen_pages")?;
    let [plain, compact, _]: [u64; 3] = serde_json::from_value(s[5].clone())?;
    let best = indexed[3][1].as_u64().ok_or("screen_indexed")?;
    let bound = s[3][1].as_u64().ok_or("screen_scope")? > 0;
    check(
        pages > 0 && best > 0 && best <= plain.min(compact),
        "screen_extent",
    )?;
    let assess = |bytes| {
        if bound {
            screen::reject(id, [pages, plain, 0], [pages, bytes, 0])
        } else {
            Some("compiler_only")
        }
    };
    let mode = if best < compact { 110 } else { 106 };
    Ok(json!([
        mode,
        assess(best),
        assess(compact),
        compact,
        s[6][1],
        id
    ]))
}

pub(super) fn plan(cases: &[Case]) -> Result<Value> {
    let (design, specs) = resident::prepare(cases)?;
    check(
        design == super::restart::RESIDENT && specs.len() == cases.len(),
        "screen_design",
    )?;
    let routes = cases
        .iter()
        .zip(&specs)
        .map(|(c, s)| pick(&c.spec, s))
        .collect::<Result<Vec<_>>>()?;
    Ok(json!([hash(PROOF.1), routes]))
}

pub(super) fn measure(cases: &[Case], meter: &Path) -> Result<(Value, Value)> {
    let plan = plan(cases)?;
    let dir = launch::fresh(b"")?;
    let mut entries = Vec::with_capacity(cases.len());
    for (i, c) in cases.iter().enumerate() {
        let r = &plan[1][i];
        let indexed = r[0] == 110;
        let timed = r[1].is_null();
        let n = if timed { PAIRS } else { 1 };
        let pair = super::pairs(meter, &dir.0, c, n, indexed)
            .map_err(|e| format!("scheduled/{}/{e}", c.spec[0]))?;
        entries.push((&c.spec, pair));
    }
    launch::image(&dir.0, b"")?;
    Ok((json!(entries), plan))
}

pub(super) fn verify(v: &Value, entries: &[Value]) -> Result<()> {
    let a = &v[7];
    let [digest, list] = a.as_array().ok_or("screen_plan")?.as_slice() else {
        return Err("screen_shape".into());
    };
    let routes = list.as_array().ok_or("screen_routes")?;
    check(
        *digest == hash(PROOF.1) && routes.len() == entries.len(),
        "screen_proof",
    )?;
    for (i, (e, r)) in entries.iter().zip(routes).enumerate() {
        check(*r == pick(&e[0], &v[4][1][i])?, "screen_choice")?;
        if !r[1].is_null() {
            let [[i, first, a, b, c, d]]: [[u64; 6]; 1] = serde_json::from_value(e[1].clone())?;
            check(
                e.as_array().is_some_and(|a| a.len() == 2)
                    && i == 0
                    && first == 0
                    && ![a, b, c, d].contains(&0),
                "screen_control",
            )?;
        } else {
            check(choice::assess(&super::points(e)?).is_some(), "screen_pairs")?;
        }
    }
    Ok(())
}

pub(in crate::native::duel) fn mode(v: &Value, i: usize) -> u64 {
    if v[7][1][i][0] == 110 { 110 } else { 106 }
}

pub(in crate::native::duel) fn spec(v: &Value, i: usize) -> Value {
    let mut s = v[2][i][0].clone();
    if mode(v, i) == 110 {
        s[5][1] = v[4][1][i][3][1].clone();
        s[6][1] = v[4][1][i][4][1].clone();
    }
    s
}

pub(super) fn summary(plan: &Value) -> Result<Value> {
    let routes = plan[1].as_array().ok_or("screen_list")?;
    let mut timed = 0;
    let mut unbound = 0;
    let mut recovered = 0;
    let mut indexed = 0;
    for r in routes {
        if r[1].is_null() {
            timed += 1;
            recovered += usize::from(!r[2].is_null());
            indexed += usize::from(r[0] == 110);
        } else {
            unbound += usize::from(r[1] == "compiler_only");
        }
    }
    let skip = routes.len() - timed;
    Ok(
        json!({"proof":plan[0],"paired":timed,"reselected":recovered,
      "paired_110":indexed,"compiler_only":unbound,"fixed_hold":skip-unbound,
      "validation_pairs":skip,"pairs":timed*PAIRS,"launch_pairs":timed*(PAIRS+super::WARM)+skip,"pairs_avoided":skip*(PAIRS+super::WARM-1),
      "fields":["candidate","hold","prior_hold","bytes106","hash106","id"],
      "dispatch":false,"promote":false}),
    )
}

#[cfg(test)]
mod tests;
