use super::*;

pub(super) fn add(jobs: &mut Vec<Value>, p: &Page) {
    let [market, sid, actor, rev] = p.at;
    let a = [1, 1, 1, rev];
    let b = [2, 1, 2, rev];
    let c = [3, 2, 1, rev];
    let pending = [4, 3, 1, rev];
    let foreign = [1, 1, 2, rev];
    let stale = [1, 1, 1, 3 - rev];
    let paid = [a, b, c, pending].map(|binding| {
        let row = &p.slots[binding[0] - 1];
        json!([
            if row[1].is_number() {
                "paid"
            } else {
                "not_paid"
            },
            binding
        ])
    });
    push(
        jobs,
        "use_payment",
        json!([1, paid]),
        json!({"paid":a,"use":"unknown","grant":false}),
    );
    push(jobs, "use_payment", json!([4, paid]), Value::Null);
    push(
        jobs,
        "use_payment",
        json!([1, [[p.checks[1]["payment"], a]]]),
        Value::Null,
    );
    let can_a = p.slots[0][2].is_number();
    let host_use = can_a && actor == 1 && rev == 2;
    let mut host = vec![
        json!([3, "preview", a]),
        json!([4, "proof", a]),
        json!([5, "report", a]),
    ];
    if can_a {
        host.push(json!([6, "read", a]));
    }
    if host_use {
        host.extend([json!([7, "use", a]), json!([7, "use", a])]);
    }
    let events = if host_use { json!([[7, a]]) } else { json!([]) };
    push(
        jobs,
        "use_host",
        json!([host, [[8, "use", a], [9, "use", b]]]),
        events.clone(),
    );
    for fact in [Some(foreign), Some(stale), Some(b), host_use.then_some(a)] {
        push(
            jobs,
            "use_match",
            json!([a, fact]),
            json!([fact == Some(a), false]),
        );
    }
    push(jobs, "use_dedup", json!([events, events]), events.clone());
    let old = [[1, 1, 1, 3 - rev], b, c];
    let previous = json!([old, [[1, old[0]], [2, b], [3, c]], [1, 2, 3], [[0, 1]]]);
    push(
        jobs,
        "use_invalidate",
        json!([[a, b, c], [], previous, [[0, 1]]]),
        json!({"affected":[0,1],"needs_use":[0,1],"reused":[2]}),
    );
    let slots = [a, b, a, c];
    let input = json!([slots, events, null, []]);
    let (missing, done, todo, open, confirmed) = if host_use {
        (
            json!([b, c]),
            json!([0, 2]),
            json!([3]),
            json!([1, 3]),
            json!([7, null, 7, null]),
        )
    } else {
        (
            json!([a, b, c]),
            json!([]),
            json!([0, 2, 3]),
            json!([0, 1, 2, 3]),
            json!([null, null, null, null]),
        )
    };
    push(jobs, "use_missing", input.clone(), missing);
    push(
        jobs,
        "use_route",
        input.clone(),
        json!([[1, done, todo], [2, [], [1]]]),
    );
    push(
        jobs,
        "use_resume",
        input,
        json!({"cursor":open[0],"pending":open,"checkpoint":[slots,events,confirmed,[]]}),
    );
    let mut grants = vec![
        json!([market, sid, 1, 1, rev, false]),
        json!([market, sid, 2, 1, rev + 1, true]),
    ];
    let mut orders = vec![];
    if actor != 0 {
        grants.clear();
        for order in 1..=4 {
            let visible = p.slots[order - 1][2].is_number();
            if visible {
                orders.push(order);
            }
            grants.push(json!([market, sid, actor, order, rev + 1, !visible]));
        }
        grants.push(json!([market, sid + 1, actor, 5, rev + 1, false]));
        grants.push(json!([market, sid, actor, 6, rev, false]));
    }
    push(
        jobs,
        "use_firewall",
        json!([a, p.at, grants]),
        json!({"host":p.at,"read":orders,"paid_visible":can_a,"grant":false}),
    );
    let other = [market, sid + 1, 4, rev];
    push(
        jobs,
        "use_export",
        json!([slots, events, null, [], other, grants, [1, 2]]),
        json!({"to":4,"confirmed":usize::from(host_use),"own":0,"visible":[],"added":[]}),
    );
}
