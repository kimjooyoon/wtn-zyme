use super::{Probe, digest, probe};
use serde_json::{Value, json};

fn witness(ticket: &Value, page: &Value) -> Value {
    let seal = digest(json!(["zyme.receipts.1", ticket, page]));
    json!([page["revision"], seal])
}

fn read(query: &Value) -> Value {
    json!([{"dispatch":false,"read":query,"payment":"unknown","retry":false}])
}

pub(super) fn cases() -> Vec<Probe> {
    let host = json!(["c".repeat(64), "buyer"]);
    let offers = [
        "offer left buyer 21 maker",
        "# unavailable",
        "offer middle buyer 40 peer",
        "offer right buyer 21 maker",
    ];
    let terms = crate::hash(format!("wtn quote v2\n4\n{}", offers.join("\n")).as_bytes());
    let approval = "a".repeat(64);
    let quote = digest(json!(["wtn-route-v1", approval, terms]));
    let buy = json!(["buy",{
        "payer":"buyer","offers":offers,"cost":82,"quote_id":quote,"approval":approval,
        "refused":null,"shortfall":0,"spend":{"free":4,"earned":78}
    }]);
    let ids = ["left", "middle", "right"];
    let query = json!({"name":"receipts","arguments":{
        "ids":ids,"purchase":{"v":2,"free":4,"offers":offers,"approval":approval,"quote_id":quote}
    }});
    let seal = digest(json!(["zyme.recovery.1", host, "buy", query["arguments"]]));
    let ticket = json!([1, "buy", seal, 3]);
    let mut omitted = buy.clone();
    omitted[1]["offers"] = json!([offers[0], offers[2], offers[3]]);
    let mut resplit = buy.clone();
    resplit[1]["spend"] = json!({"free":3,"earned":79});
    let mut cases = Vec::new();
    for (review, expected) in [
        (&buy, &ticket),
        (&omitted, &Value::Null),
        (&resplit, &Value::Null),
    ] {
        cases.push(probe(
            "wtn-zyme#recovery_step.review_recovery_capsule",
            "save_review",
            json!([host, review]),
            json!([expected]),
        ));
    }
    let cost = json!([{"count":1,"cost":4},{"count":2,"cost":11}]);
    let maker = json!(["commit_group", ids, cost]);
    let earnings = json!({"name":"earnings","arguments":{
        "who":"buyer","ids":ids,"cost":cost,"revision":"latest","summary":true
    }});
    let group = digest(json!([
        "zyme.recovery.1",
        host,
        "commit_group",
        earnings["arguments"]
    ]));
    let saved = json!([1, "commit_group", group, 3]);
    for cut in ["before_append", "after_append", "after_commit", "unknown"] {
        for (input, capsule, request) in [(&buy, &ticket, &query), (&maker, &saved, &earnings)] {
            cases.push(probe(
                "wtn-zyme#recovery_step.recovery_query_selector",
                "recover_read",
                json!([host, input, capsule, [input[0], cut, null]]),
                read(request),
            ));
        }
    }
    for foreign in [json!(["d".repeat(64), "buyer"]), json!([host[0], "peer"])] {
        cases.push(probe(
            "wtn-zyme#recovery_step.receipt_scope_match",
            "review_bound",
            json!([foreign, buy, ticket]),
            json!([false]),
        ));
    }
    let revision = "e".repeat(64);
    let shared = [21, 2, 19, 2, 17, 6];
    let page = json!({
        "revision":revision,"day":7,"positions":[0,1,0],
        "columns":["gross","fee","net","free","earned","day"],
        "rows":[shared,[40,2,38,0,38,7]],
        "purchase":{"payment":"paid","v":2,"quote_id":quote,"orders":3,
            "content":"unchecked","submission":"unproven","funding":"unverified","retry_payment":false}
    });
    let anchor = witness(&ticket, &page);
    let mut stale = page.clone();
    stale["revision"] = json!("f".repeat(64));
    for (returned, expected) in [(&page, json!([[revision, 3, 2]])), (&stale, json!([null]))] {
        cases.push(probe(
            "wtn-zyme#recovery_step.receipt_revision_join",
            "receipt_join",
            json!([host, buy, ticket, anchor, returned]),
            expected,
        ));
    }
    let paid = json!({
        "reported":"paid","paid":3,"orders":3,"sum":[82,6,76,4,72],
        "authority":false,"dispatch":false,"retry":false,"content":"unchecked",
        "submission":"unproven","funding":"unverified"
    });
    let mut partial = page.clone();
    partial["positions"] = json!([0, "disputed", 0]);
    partial["rows"] = json!([shared]);
    partial["purchase"]["payment"] = json!("not_paid");
    let mut pending = paid.clone();
    pending["reported"] = json!("not_paid");
    pending["paid"] = json!(2);
    pending["sum"] = json!([42, 4, 38, 4, 34]);
    cases.push(probe(
        "wtn-zyme#recovery_step.receipt_position_expansion",
        "receipt_rows",
        json!([host, buy, ticket, witness(&ticket, &partial), partial]),
        json!([
            pending,
            ["left", shared],
            ["middle", "disputed"],
            ["right", shared]
        ]),
    ));
    for row in [
        [39, 2, 37, 0, 37, 7],
        [40, 1, 39, 0, 39, 7],
        [40, 2, 37, 0, 37, 7],
        [40, 2, 38, 1, 38, 7],
    ] {
        let mut bad = page.clone();
        bad["rows"][1] = json!(row);
        cases.push(probe(
            "wtn-zyme#recovery_step.payment_term_reconciliation",
            "receipt_status",
            json!([host, buy, ticket, witness(&ticket, &bad), bad]),
            json!([{"reported":"unknown","authority":false,"retry":false,"dispatch":false}]),
        ));
    }
    cases.push(probe(
        "wtn-zyme#recovery_step.post_payment_error_split",
        "receipt_errors",
        json!([host,buy,ticket,anchor,page,{"next_error":"offline","earnings_error":"timeout"}]),
        json!([{"payment":paid,"diagnostics":["earnings_error","next_error"],
            "dispatch":false,"retry":false}]),
    ));
    let uncertain = json!(["buy","after_append",{"status":"durability_uncertain"}]);
    let mut truncated = query.clone();
    truncated["arguments"]["ids"] = json!(["left", "middle"]);
    for (actions, allowed) in [
        (
            json!([{"name":"buy"},truncated,{"name":"commit_exact"}]),
            &Value::Null,
        ),
        (json!([{"name":"buy"},truncated,query,query]), &query),
    ] {
        cases.push(probe(
            "wtn-zyme#recovery_step.uncertain_action_filter",
            "safe_followups",
            json!([host, buy, ticket, uncertain, actions]),
            read(allowed),
        ));
    }
    let record = digest(json!(["zyme.confirmed.1", ticket, anchor, paid]));
    for prior in [Value::Null, json!(record)] {
        cases.push(probe(
            "wtn-zyme#recovery_step.recovery_replay_guard",
            "receipt_replay",
            json!([host,buy,ticket,anchor,page,prior]),
            json!([{"reported":"paid","record":record,"dispatch":false,"retry":false,"authority":false}]),
        ));
    }
    for (first, second, diff) in [
        ("deadbe", "dec0beef", [1, 1]),
        ("deadbe", "deadbe00", [0, 3]),
    ] {
        cases.push(probe(
            "wtn-zyme#recovery_step.recovery_quarantine",
            "replay_fence",
            json!([host,buy,ticket,uncertain,["deadbeef",first,second]]),
            json!([{"dispatch":false,"retry":false,"payment":"unknown","read":null,"divergence":diff}]),
        ));
    }
    cases
}
