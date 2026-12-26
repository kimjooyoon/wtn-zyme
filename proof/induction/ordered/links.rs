use crate::{
    cases::metadata,
    oracle::{frame, packet},
    source,
    wire::{Wire, sha},
    witness::Kernel,
};
use serde_json::{Value, json, to_vec};

fn import(linked: bool) -> Value {
    let meta = metadata();
    let mut report = json!({"totals":[0,0,4]});
    if linked {
        let (a, b) = ("a".repeat(64), "b".repeat(64));
        report["replay"] = json!({"v":1,"queries":3,"rejected_pins":1,
            "checked":[[a,a,2,true,a,b],[b,b,2,false,a,b]]});
    }
    json!([60,meta,[[16,report],[33,{"rust":{"transfers":2}}]]])
}

fn policy(host: &mut Wire, stamp: &Value, linked: bool) -> Value {
    assert_eq!(
        source(host),
        json!([stamp[1], stamp[2][0], stamp[2][1], stamp[2][2]])
    );
    let view = host.ask(json!([59, [192], 2048]));
    let rows = &view[1]["data"];
    assert_eq!(view[0], 59);
    assert_eq!(rows[0][0], 192);
    let expected = if linked {
        "replayed"
    } else {
        "verify_equivalence"
    };
    assert_eq!(rows[3], json!([192, 190, expected, [], "observed"]));
    assert_eq!(rows[4], json!([192, 191, "blocked", ["v1"], "observed"]));
    assert_eq!(
        &rows.as_array().unwrap()[5..],
        stamp[2][5].as_array().unwrap()
    );
    rows.clone()
}

fn install(host: &mut Wire, linked: bool, kernel: &mut Kernel) -> Value {
    let req = import(linked);
    let stamp = host.ask(req.clone());
    assert_eq!(stamp[0], 60);
    assert_eq!(stamp[1], sha(&to_vec(&stamp[2]).unwrap()));
    assert_eq!(stamp[2][1], req[1]);
    let pins: Vec<_> = req[2]
        .as_array()
        .unwrap()
        .iter()
        .map(|item| json!([item[0], sha(&to_vec(&item[1]).unwrap())]))
        .collect();
    assert_eq!(stamp[2][2], json!(pins));
    assert_eq!(stamp[2][4], json!([[190, 4], [191, 2]]));
    assert_eq!(
        stamp[2][5],
        if linked {
            json!([[192, 190, 1, 1, 1, 3]])
        } else {
            json!([])
        }
    );
    let view = policy(host, &stamp, linked);
    kernel.links(&stamp[2][5], &view);
    stamp
}

pub fn check(host: &mut Wire, all: &[(Value, Value)], kernel: &mut Kernel) -> (Value, usize) {
    let start = host.calls;
    let base = install(host, false, kernel);
    let active = install(host, true, kernel);
    assert_ne!(base[1], active[1]);
    let sample = [0, 193, 197, 198];
    for id in sample {
        let (rev, rows) = &all[id];
        let result = frame(rev, rows);
        let answer = host.ask(json!([60, "ordered_reuse", rev, rows]));
        assert_eq!(answer, packet(rev, rows, result));
        crate::query(host, rev, rows, &answer, result);
        policy(host, &active, true);
    }
    let mut altered = import(true);
    altered[2][0][1]["replay"]["checked"][1][5] = json!("a".repeat(64));
    let mut repeated = import(true);
    let rows = repeated[2][0][1]["replay"]["checked"]
        .as_array_mut()
        .unwrap();
    rows.push(rows[1].clone());
    let mut late = import(false);
    late[2][1][1]["rust"]["transfers"] = json!(-1);
    let mut rejected = 0;
    for (req, error) in [
        (altered, json!([-1, 31, 1])),
        (repeated, json!([-1, 31, 2])),
        (late, json!([-1, 27, 191])),
    ] {
        assert_eq!(host.ask(req), error);
        policy(host, &active, true);
        rejected += 1;
    }
    assert_eq!(host.ask(import(false)), base);
    policy(host, &base, false);
    let checks = sample.len() + rejected + 3;
    assert_eq!(host.calls - start, checks * 3 + sample.len());
    (
        json!({"policy":checks,"rollback":rejected,"synthetic":sample.len(),"required":[192,191,"v1"]}),
        checks,
    )
}
