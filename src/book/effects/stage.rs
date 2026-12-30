use super::{Proposal, R, Value, fused, json, prepare};
use fused::snapshot::stage::{Pending, finish, line};
use std::io::{BufRead, Write};

pub const OP: u8 = 148;
pub const MAX_GRANTS: usize = 768;

fn begin(input: &mut impl BufRead) -> R<(Proposal, u64)> {
    let row = line(input, crate::LIMIT, 0)?;
    let [family, op, offset, approved, request] = row.as_slice() else {
        return Err((27, 0));
    };
    if family != 64 || op != OP {
        return Err((27, 1));
    }
    let start = offset.as_u64().ok_or((27, 2))?;
    let plan = prepare(request, approved, &crate::library::Bank::default())?;
    if start
        .checked_add(plan.limits.terms()[2])
        .is_none_or(|n| n > fused::recovery::CAP)
    {
        return Err((4, 2));
    }
    Ok((plan, start))
}

fn choose(plan: Proposal, start: u64, rows: Vec<Value>) -> R<(Value, Option<Pending>)> {
    let review = plan.review(&Value::Array(rows))?;
    let deny = &review.masks[..plan.routes().count()];
    let Some(op) = review.choice else {
        return Ok((json!([64, OP, null, deny, null, 0, false]), None));
    };
    let draft = if op == plan.base.op {
        plan.draft
    } else {
        let (route, program) = plan.alt.ok_or((31, 1))?;
        if op != route.op {
            return Err((31, 1));
        }
        plan.draft.into_program(&program, route.tag)?
    };
    let pending = Pending::bind(draft, start, &plan.approved)?;
    let (key, n) = pending.binding();
    Ok((json!([64, OP, op, deny, key, n, false]), Some(pending)))
}

fn send(out: &mut impl Write, value: Value) -> R<()> {
    writeln!(out, "{value}")
        .and_then(|_| out.flush())
        .map_err(|_| (11, 0))
}

pub fn serve(mut input: impl BufRead, mut out: impl Write) -> R<()> {
    let (plan, start) = begin(&mut input)?;
    send(&mut out, plan.quote(&Value::Null)?)?;
    let (note, pending) = choose(plan, start, line(&mut input, MAX_GRANTS, 1)?)?;
    send(&mut out, note)?;
    if let Some(pending) = pending {
        finish(input, out, pending).map(drop)
    } else if input.fill_buf().map_err(|_| (11, 1))?.is_empty() {
        Ok(())
    } else {
        Err((25, 1))
    }
}
