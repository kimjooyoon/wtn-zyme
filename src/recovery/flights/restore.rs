use super::{BYTES, CALLS, MAX, R, ReadPlan, Source, Value, bounded, json, pin};
use crate::recovery::TicketTable;

fn list(v: &Value) -> R<&[Value]> {
    v.as_array()
        .filter(|r| (1..=CALLS).contains(&r.len()))
        .map(Vec::as_slice)
        .ok_or((27, 3))
}

fn originals(v: &Value) -> R<Vec<&Value>> {
    if v.is_array() {
        return Ok(list(v)?.iter().collect());
    }
    if !v.as_object().is_some_and(|m| m.len() == 2) {
        return Err((27, 3));
    }
    let rows = list(&v["rows"])?;
    let order = list(&v["order"])?;
    let mut inputs = Vec::with_capacity(order.len());
    let mut seen = 0;
    for key in order {
        let i = key
            .as_u64()
            .and_then(|v| usize::try_from(v).ok())
            .filter(|&i| i <= seen)
            .ok_or((27, 3))?;
        inputs.push(rows.get(i).ok_or((27, 3))?);
        seen += usize::from(i == seen);
    }
    if seen != rows.len() {
        return Err((27, 3));
    }
    Ok(inputs)
}

impl<'a> ReadPlan<'a> {
    pub fn restore(live: &'a Value, saved: &Value, approvals: &Value, events: &Value) -> R<Self> {
        let seal = saved.as_str().filter(|s| pin(s)).ok_or((27, 2))?;
        let events = events
            .as_array()
            .filter(|v| (1..=CALLS).contains(&v.len()))
            .ok_or((27, 4))?;
        bounded(&(75, live, saved, approvals, events))?;
        let inputs = originals(approvals)?;
        let mut reads = Vec::new();
        let table = TicketTable::build(live, &inputs, |r| reads.push(r.request()))?;
        if table.fingerprint(&inputs)?.0 != seal {
            return Err((27, 2));
        }
        let (owners, mapping) = table.rows(live).ok_or((31, 0))?;
        if owners.len() != reads.len() {
            return Err((31, 0));
        }
        let mut sources = Vec::with_capacity(owners.len());
        for ((_, ticket), read) in owners.iter().zip(reads) {
            sources.push(Some(Source {
                op: ticket[1].as_str().ok_or((31, 0))?,
                seal: ticket[2].as_str().ok_or((31, 0))?,
                read: Some(read),
                index: None,
            }));
        }
        Self::select(live, &mut sources, Some(mapping), events)
    }
}

pub(in crate::recovery) fn batch(frame: &Value) -> R<Value> {
    let [_, live, saved, approvals, events] = frame.as_array().ok_or((27, 0))?.as_slice() else {
        return Err((27, 0));
    };
    let plan = ReadPlan::restore(live, saved, approvals, events)?;
    serde_json::to_value(plan.output()).map_err(|_| (27, 0))
}

pub(in crate::recovery) fn schema() -> [Value; 2] {
    [
        json!({"wire":[75,"live_binding","saved_sha256","rows","events"],
        "save":[74,"binding","approved[]",0],"keep":1,
        "rows":["approved[]",{"rows":"first_use[]","order":"index0[]"}],
        "events":[1,CALLS,"[original_index0,observation,allowed_actions?]"],
        "limits":[CALLS,MAX,BYTES],"dispatch":false,"retry":false}),
        json!({"out":super::schema()[1]["out"],
        "scope":"review_table","observations":"recover_batch","digest":"trusted_host",
        "reject":["scope","revision","approval_change","bad_event"],
        "hold":null,"order":"first_eligible","payment":"unknown",
        "authority":[],"dispatch":false,"retry":false}),
    ]
}
