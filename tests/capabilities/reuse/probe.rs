use super::{Agent, Value, fresh, grant, json, page};

fn request(a: &mut Agent, args: Value) -> Value {
    a.tool(&json!({"call":"task","args":args,"remaining":16384,"tokens":4096,"take":64}))
}

fn step(a: &mut Agent, args: Value) -> Value {
    let mut r = request(a, args);
    assert!(r.get("fault").is_none(), "{r}");
    let x = r["data"][0].take();
    for f in ["retry", "grant", "dispatch"] {
        assert_eq!(x[f], false);
    }
    if x.get("next").is_some() {
        assert_eq!(x["link"][0], r["ref"]);
        assert_eq!(x["link"][1].as_str().unwrap().len(), 64);
    } else {
        assert!(x.get("link").is_none())
    }
    x
}

fn start(a: &mut Agent, unit: u64) -> Value {
    let f = grant();
    let v = step(a, json!(["reuse", 5, f[0], f[1], [unit, 100, 3, 24]]));
    assert_eq!(v["next"]["name"], "match_paid");
    assert_eq!(
        v["next"]["arguments"]["min_earned"],
        (unit + 1).min(1_000_000_000)
    );
    v
}

fn feed(state: &Value, body: &Value) -> Value {
    json!([
        "reuse",
        6,
        state["link"],
        [state["next"]["arguments"], body]
    ])
}

fn reject(a: &mut Agent, args: Value) {
    let r = request(a, args);
    assert!(r.get("fault").is_some() && r.get("ref").is_none(), "{r}");
}

fn block(items: &[(&str, u64)], next: Option<&str>) -> Value {
    let mut x = page(None, next, items)[1].take();
    if next.is_some() {
        x["scanned"] = 256.into()
    }
    x
}

#[test]
fn closes_only_on_exact_coverage_and_then_checks_the_preview() {
    let mut a = fresh();
    for id in [627, 632] {
        let out = a.tool(&json!({"call":"find","args":["show",id],"tokens":384,"remaining":2048}));
        assert_eq!(out["data"][0][0], id, "{out}");
        assert_eq!(out["data"][1]["dispatch"], false);
        assert!(out.get("next").is_none(), "{out}");
    }
    let first = start(&mut a, 2);
    let p = step(
        &mut a,
        feed(
            &first,
            &block(&[("a123456789012", 95), ("b", 76)], Some("x")),
        ),
    );
    assert_eq!(p["state"], "read");
    let empty = step(&mut a, feed(&p, &block(&[], Some("y"))));
    assert_eq!(empty["next"]["arguments"]["cursor"], "y");
    assert_eq!(empty["next"]["arguments"]["min_earned"], 3);
    let eligible = step(&mut a, feed(&empty, &block(&[("c", 76)], Some("z"))));
    assert_eq!(eligible["pick"], json!([6, 148, 24]));
    assert_eq!(
        eligible["next"]["arguments"]["candidates"],
        json!(["b", "c"])
    );
    let v = json!({"revision":"a".repeat(64),"status":"preview","eligible":true,"event_bytes":24,
        "who":"m","day":0,"ids":["c","b"],"sources":["s","s"],"gross":154,"fee":2,"net":152,
        "free":0,"earned":152,"cost":4,"margin":148,"scanned":2});
    let binding = feed(&eligible, &v);
    for k in [
        "min_margin",
        "unit_cost",
        "if_revision",
        "candidates",
        "prepare",
        "limit",
        "max_event_bytes",
    ] {
        let mut x = binding.clone();
        x[3][0].as_object_mut().unwrap().remove(k);
        reject(&mut a, x)
    }
    for (k, bad) in [
        ("ticket", json!("forbidden")),
        ("ids", json!(["b", "b"])),
        ("day", json!(1)),
        ("margin", json!(149)),
    ] {
        let mut x = binding.clone();
        x[3][1][k] = bad;
        reject(&mut a, x)
    }
    let r = step(&mut a, binding);
    assert_eq!(r["state"], "review");
    let edges = request(&mut a, json!(["edges", eligible["link"][0]]));
    assert!(edges["data"].as_array().unwrap().contains(&json!([
        "projection",
        627,
        3,
        3,
        7,
        7,
        "covered"
    ])));
    assert!(!edges.to_string().contains("a123456789012"));
    assert_eq!(
        request(&mut a, json!(["links", p["link"][0]]))["data"],
        json!([
            [p["link"][0], "uses", first["link"][0]],
            [empty["link"][0], "uses", p["link"][0]]
        ])
    );
}

#[test]
fn rejects_unbound_observations_below_floor_and_incomplete_scans() {
    let mut a = fresh();
    let first = start(&mut a, 2);
    let input = feed(&first, &block(&[("b", 76)], Some("x")));
    reject(&mut fresh(), input.clone());
    for (at, x) in [
        ("/2/1", json!("0".repeat(64))),
        ("/3/0/min_earned", json!(2)),
        ("/3/0/limit", json!(63)),
        ("/3/1/skipped_programs", json!(1)),
        ("/3/1/scanned", json!(1)),
        ("/3/1/source", json!("d")),
        ("/3/1/gross", json!(0)),
        ("/3/1/who", json!("another")),
    ] {
        let mut bad = input.clone();
        *bad.pointer_mut(at).unwrap() = x;
        reject(&mut a, bad)
    }
    reject(&mut a, feed(&first, &block(&[("b", 2)], None)));
    let mut r = step(&mut a, input.clone());
    reject(&mut a, feed(&r, &block(&[("b", 99)], None)));
    let mut drift = block(&[("c", 76)], None);
    drift["revision"] = "b".repeat(64).into();
    reject(&mut a, feed(&r, &drift));
    reject(&mut a, json!(["reuse", 2, r["link"], [0, 0, 3, 24]]));
    for i in 1..16 {
        r = step(&mut a, feed(&r, &block(&[], Some(&format!("x{i}")))));
    }
    assert_eq!(r["reason"], "scan_cap");
    reject(&mut a, input);
}

#[test]
fn missing_and_unprofitable_rows_cannot_win() {
    let mut a = fresh();
    let f = start(&mut a, 2);
    let single = step(&mut a, feed(&f, &block(&[("a123456789012", 95)], None)));
    assert_eq!(single["reason"], "min_margin");
    let v = start(&mut a, 256_000_000_000);
    reject(&mut a, feed(&v, &block(&[("b", 1_000_000_000)], None)));
    let none = step(&mut a, feed(&v, &block(&[], None)));
    assert_eq!(none["reason"], "no_fit");
    let z = start(&mut a, 0);
    let x = step(&mut a, feed(&z, &block(&[("b", 100)], None)));
    assert_eq!(x["pick"], json!([2, 100, 12]));
}
