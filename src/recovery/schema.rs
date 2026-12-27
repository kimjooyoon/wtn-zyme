use super::*;

pub(crate) struct Step {
    pub id: u16,
    pub key: &'static str,
    pub name: &'static str,
    pub arity: usize,
    pub tags: &'static str,
}

#[rustfmt::skip]
pub(crate) const STEPS: &[Step] = &[
    Step{id:750,key:"recovery_step.review_recovery_capsule",name:"save_review",arity:2,tags:"save_review buy quote verify_purchase offers spent split before lost reply"},
    Step{id:751,key:"recovery_step.receipt_scope_match",name:"review_bound",arity:3,tags:"review_bound receipts reconnect market actor payer maker binding"},
    Step{id:752,key:"recovery_step.recovery_query_selector",name:"recover_read",arity:4,tags:"recover_read lost reply buy maker reconcile earnings receipts restart"},
    Step{id:753,key:"recovery_step.uncertain_action_filter",name:"safe_followups",arity:5,tags:"safe_followups uncertain retry duplicate payment allowed actions"},
];

const FIELDS: [&str; 5] = [
    "[market_sha256,actor]",
    "[buy,quote]|[maker_op,ids,cost]",
    "host_ticket",
    "[op,cut,reply|null]",
    "actions",
];

pub(crate) fn templates() -> impl Iterator<Item = Value> {
    STEPS.iter().map(|s| {
        let mut expr = vec![json!(s.name)];
        expr.extend((0..s.arity).map(|i| json!({"1":[i]})));
        json!([s.name,&FIELDS[..s.arity],[1,s.arity,[expr],[{"0":[0]}]]])
    })
}

pub(crate) fn describe(key: &str) -> Option<[Value; 2]> {
    let step = STEPS.iter().find(|s| s.key == key)?;
    let mut info = json!({
        "call":"task","args":["run",step.name,&FIELDS[..step.arity]],
        "authority":"none","dispatch":false,"retry":false
    });
    let mut boundary = json!({
        "maker_op":["commit_exact","reuse_exact","commit_group"],
        "keep":["approved_input","ticket_separately"],"max_ids":MAX,
        "scope":"host","save":"save_review","input":"quote|quotes.winner"
    });
    info["out"] = match step.name {
        "save_review" => json!("ticket|null"),
        "review_bound" => json!("bool"),
        _ => {
            boundary["cut"] = json!(["unknown", "before_append", "after_append", "after_commit"]);
            json!("read:{name,arguments}|null")
        }
    };
    Some([info, boundary])
}
