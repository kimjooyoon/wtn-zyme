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
    Step{id:761,key:"recovery_step.receipt_revision_join",name:"receipt_join",arity:5,tags:"receipt_join purchase single revision page cursor pinned witness"},
    Step{id:762,key:"recovery_step.receipt_position_expansion",name:"receipt_rows",arity:5,tags:"receipt_rows repeated positions payout by original order"},
    Step{id:763,key:"recovery_step.payment_term_reconciliation",name:"receipt_status",arity:5,tags:"receipt_status reported paid payment not_paid unknown gross fee net amount"},
];

const FIELDS: [&str; 5] = [
    "[market_sha256,actor]",
    "[buy,quote]|[maker_op,ids,cost]",
    "host_ticket",
    "[op,cut,reply|null]",
    "actions",
];
const PAGE: [&str; 5] = [
    FIELDS[0],
    "[buy,quote]",
    FIELDS[2],
    "host_witness",
    "receipts.structuredContent",
];

impl Step {
    fn page(&self) -> bool {
        self.name.starts_with("receipt_")
    }
    fn fields(&self) -> &'static [&'static str] {
        if self.page() {
            &PAGE
        } else {
            &FIELDS[..self.arity]
        }
    }
}

pub(crate) fn templates() -> impl Iterator<Item = Value> {
    STEPS.iter().map(|s| {
        let mut expr = vec![json!(if s.page() { "receipt_join" } else { s.name })];
        expr.extend((0..s.arity).map(|i| json!({"1":[i]})));
        let mut nodes = vec![Value::Array(expr)];
        let outputs = match s.name {
            "receipt_join" => json!([{"0":[0,0]}]),
            "receipt_status" => json!([{"0":[0,1]}]),
            "receipt_rows" => {
                nodes.push(json!(["receipt_rows",{"0":[0,2]}]));
                json!([{"0":[0,1]},["spread",{"0":[1]}]])
            }
            _ => json!([{"0":[0]}]),
        };
        json!([s.name, s.fields(), [1, s.arity, nodes, outputs]])
    })
}

pub(crate) fn describe(key: &str) -> Option<[Value; 2]> {
    let step = STEPS.iter().find(|s| s.key == key)?;
    let mut info = json!({
        "call":"task","args":["run",step.name,step.fields()],
        "authority":"none","dispatch":false,"retry":false
    });
    let mut boundary = json!({
        "maker_op":["commit_exact","reuse_exact","commit_group"],
        "keep":["approved_input","ticket_separately"],"max_ids":MAX,
        "scope":"host","save":"save_review","input":"quote|quotes.winner"
    });
    if step.page() {
        boundary = json!({"witness":"Review::witness","scope":"pinned_wtn_response","save":"save_review",
            "sum":["gross","fee","net","free","earned"],"authority":"none"});
    }
    info["out"] = match step.name {
        "receipt_join" => json!("[revision,orders,rows]|null"),
        "receipt_rows" => json!("status+[id,payout|phase]*"),
        "receipt_status" => json!("reported,paid,orders,sum"),
        "save_review" => json!("ticket|null"),
        "review_bound" => json!("bool"),
        _ => {
            boundary["cut"] = json!(["unknown", "before_append", "after_append", "after_commit"]);
            json!("read:{name,arguments}|null")
        }
    };
    Some([info, boundary])
}
