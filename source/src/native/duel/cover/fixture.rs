use crate::{Value, hash};
use serde_json::json;
pub(super) struct Case {
    pub deals: Vec<u8>,
    pub needs: Vec<u8>,
    pub binding: Value,
    pub rows: Value,
}

pub(super) fn build(holdout: bool) -> Case {
    let body = hash(b"x");
    let env="text-".to_string()+&hash(b"has TEXT, lacks TEXT, starts TEXT, ends TEXT, bytes|words|lines >=|<=|= N, or each RULE for every line");
    let deals = format!(
        "deposit buyer 1000\ndeposit maker 500\noffer a buyer 10 sha256-{body}\nprove a maker 78\n"
    );
    let mut needs = format!("provenance v by maker \"wtn-version body={body} claim=a\"\n");
    let checks = ["has x", "lacks x", "starts x", "ends x", "words = 1"];
    for (i, rule) in checks.iter().enumerate() {
        if (holdout && i == 3) || (!holdout && i == 4) {
            continue;
        }
        let key = "check-".to_string() + &hash(rule.as_bytes());
        let scope = if i == 1 { "failed" } else { "tested" };
        let run = hash(format!("wtn-run-v1 {key} - {scope} {body}").as_bytes());
        needs += &format!(
            "evidence run{i} by maker about v level=executed \"wtn-check name=r{i} check={key} input=- env={env} policy=tested scope={scope} run={run}\"\n"
        );
    }
    if holdout {
        needs += "retract v by maker\n"
    }
    let mut rows = vec![];
    for i in 0..if holdout { 9 } else { 16 } {
        let mut list = vec![];
        for (j, &check) in checks[..4].iter().enumerate() {
            let arm = if holdout {
                if j % 2 == 0 { i % 3 } else { i / 3 }
            } else {
                (i >> j) & 1
            };
            let policy = ["tested", "proved", "assumed"][arm];
            let mut q = json!({"name":format!("r{j}"),"check":check,"policy":policy});
            if holdout && j == 2 && arm == 2 {
                q["environment"] = json!("other")
            }
            list.push(q);
        }
        if holdout {
            list.rotate_left(i % 4)
        }
        rows.push(json!({"id":"v","conditions":list}))
    }
    let binding = json!([
        hash(b"temporary"),
        null,
        hash(deals.as_bytes()),
        hash(needs.as_bytes()),
        hash(b"pinned_pair"),
        hash(env.as_bytes())
    ]);
    Case {
        deals: deals.into_bytes(),
        needs: needs.into_bytes(),
        rows: Value::Array(rows),
        binding,
    }
}
