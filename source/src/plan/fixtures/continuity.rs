use super::Probe;
use serde_json::{Value, json};

mod crash;
mod feedback;
mod recovery;

fn probe(id: &'static str, op: &'static str, args: Value, want: Value) -> Probe {
    Probe { id, op, args, want }
}

fn digest(value: Value) -> String {
    crate::hash(&serde_json::to_vec(&value).unwrap())
}

pub(super) fn cases() -> Vec<Probe> {
    let mut cases = recovery::cases();
    cases.extend(consumption());
    cases.extend(feedback::cases());
    cases.extend(crash::cases());
    cases
}

fn consumption() -> Vec<Probe> {
    let a = [11, 71, 3, 5];
    let b = [22, 71, 3, 5];
    let c = [33, 73, 4, 5];
    let d = [44, 74, 4, 5];
    let e = [55, 75, 5, 5];
    let other = [11, 71, 4, 5];
    let events = json!([[1, a], [2, b], [3, c], [4, d], [5, e]]);
    let edges = [[0, 1], [0, 2], [1, 3], [2, 3]];
    let repeated = [a, other, other, b];
    let grants = json!([
        [41, 51, 3, 11, 8, false],
        [41, 51, 3, 22, 9, true],
        [41, 51, 3, 33, 9, false],
        [41, 52, 3, 22, 9, false],
        [42, 51, 3, 22, 9, false],
        [41, 51, 4, 22, 9, false]
    ]);
    vec![
        probe(
            "wtn-zyme#consumption_check.payment_fact_projection",
            "use_payment",
            json!([11, [["paid", b], ["unknown", c], ["paid", a]]]),
            json!({"paid":a,"use":"unknown","grant":false}),
        ),
        probe(
            "wtn-zyme#consumption_check.host_event_normalization",
            "use_host",
            json!([
                [
                    [1, "read", a],
                    [2, "proof", a],
                    [3, "preview", a],
                    [4, "report", b],
                    [5, "use", a],
                    [5, "use", a]
                ],
                [[1, "use", b], [6, "use", c]]
            ]),
            json!([[5, a]]),
        ),
        probe(
            "wtn-zyme#consumption_check.order_content_join",
            "use_match",
            json!([a, b]),
            json!([false, false]),
        ),
        probe(
            "wtn-zyme#consumption_check.consumption_event_dedup",
            "use_dedup",
            json!([[[2, b], [1, a]], [[2, b], [3, c], [2, b], [1, a]]]),
            json!([[1, a], [2, b], [3, c]]),
        ),
        probe(
            "wtn-zyme#consumption_check.dependent_use_invalidation",
            "use_invalidate",
            json!([
                [[11, 99, 3, 6], b, c, d, e],
                events,
                [[a, b, c, d, e], events, [1, 2, 3, 4, 5], edges],
                edges
            ]),
            json!({"affected":[0,1,2,3],"needs_use":[0,1,2,3],"reused":[4]}),
        ),
        probe(
            "wtn-zyme#consumption_check.missing_use_query",
            "use_missing",
            json!([repeated, [[4, a], [5, b]], null, []]),
            json!([other]),
        ),
        probe(
            "wtn-zyme#consumption_check.missing_use_query",
            "use_missing",
            json!([repeated, [[4, a], [5, b], [6, other]], null, []]),
            json!([]),
        ),
        probe(
            "wtn-zyme#consumption_check.consumer_work_routing",
            "use_route",
            json!([repeated, [[4, a], [5, b]], null, []]),
            json!([[3, [0, 3], []], [4, [], [1, 2]]]),
        ),
        probe(
            "wtn-zyme#consumption_check.partial_batch_resume",
            "use_resume",
            json!([[a, b, c], [[9, b]], null, []]),
            json!({"cursor":0,"pending":[0,2],"checkpoint":[[a,b,c],[[9,b]],[null,9,null],[]]}),
        ),
        probe(
            "wtn-zyme#consumption_check.receipt_capability_firewall",
            "use_firewall",
            json!([b, [41, 51, 3, 8], grants]),
            json!({"host":[41,51,3,8],"read":[33],"paid_visible":false,"grant":false}),
        ),
        probe(
            "wtn-zyme#consumption_check.downstream_use_isolation",
            "use_export",
            json!([
                [a, a, b, c],
                [[1, a], [2, a], [3, b], [4, c]],
                null,
                [],
                [41, 51, 7, 8],
                grants,
                [11, 33]
            ]),
            json!({"to":7,"confirmed":2,"own":0,"visible":[],"added":[]}),
        ),
    ]
}
