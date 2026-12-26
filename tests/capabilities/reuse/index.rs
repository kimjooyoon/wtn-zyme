use super::{Agent, Value, fixture, fresh, json, page, reply};

fn task(a: &mut Agent, args: Value) -> Value {
    a.tool(&json!({"call":"task","args":args,"remaining":16384,"tokens":4096,"take":64}))
}
fn opened(a: &mut Agent, f: &Value) -> Value {
    let r = task(a, json!(["reuse", 0, f[0], f[1], f[3]]));
    assert!(r["fault"].is_null(), "{r}");
    assert_eq!(r["data"][0]["link"][0], r["ref"]);
    assert_eq!(r["data"][0]["link"][1].as_str().unwrap().len(), 64);
    r["data"][0].clone()
}
fn plan(link: &Value) -> Value {
    json!(["reuse", 2, link, [2, 100, 3, 24]])
}
fn refuse(a: &mut Agent, args: Value) {
    let r = task(a, args);
    assert!(r.get("fault").is_some() && r.get("ref").is_none(), "{r}");
}

#[test]
fn cached_policy_uses_the_exact_session_and_expires() {
    for id in [616, 617, 620, 624] {
        let r = fresh().request(&json!([56, ["show", id]])).unwrap();
        assert_eq!(r[1]["data"].as_array().unwrap().len(), 2, "{r}");
    }
    let mut a = fresh();
    let f = fixture();
    let s = opened(&mut a, &f);
    let link = &s["link"];
    assert_eq!(s["state"], "ready");
    let fit = task(&mut a, plan(link));
    assert_eq!(fit["data"], reply(&mut fresh(), &f)["data"]);
    assert_eq!(
        task(&mut a, json!(["links", fit["ref"]]))["data"],
        json!([[2, "uses", 1]])
    );
    let edges = task(&mut a, json!(["edges", 1]));
    assert!(!edges.to_string().contains("outside"));
    assert!(
        edges["data"]
            .as_array()
            .unwrap()
            .iter()
            .any(|r| r[0] == "checked" && r[1] == 616 && r[2] == 8)
    );
    let mut other = fresh();
    refuse(&mut other, plan(link));
    let mut changed = f.clone();
    changed[1] = json!(["outside"]);
    let other_link = opened(&mut other, &changed)["link"].clone();
    assert_eq!(link[0], other_link[0]);
    assert_ne!(link[1], other_link[1]);
    refuse(&mut other, plan(link));
    refuse(&mut a, plan(&other_link));
    refuse(&mut a, plan(&json!([2, link[1]])));
    for _ in 0..8 {
        opened(&mut a, &f);
    }
    refuse(&mut a, plan(link));
}

#[test]
fn append_requires_the_actual_ordered_chain_and_a_terminal_page() {
    let mut a = fresh();
    let mut f = fixture();
    f[3] = json!([]);
    let start = opened(&mut a, &f);
    let first = page(None, Some("x"), &[("outside", 300)]);
    let last = page(Some("x"), None, &[("b", 76), ("c", 76)]);
    assert_eq!(start["next"]["arguments"], first[0]);
    let n = task(&mut a, json!(["reuse", 1, start["link"], first]))["data"][0].clone();
    let link = &n["link"];
    assert_eq!(n["next"]["arguments"], last[0]);
    refuse(&mut a, plan(link));
    refuse(&mut a, json!(["reuse", 4, link, [[2, 100, 3, 24]]]));
    for bad in [
        first.clone(),
        page(Some("x"), None, &[("outside", 300)]),
        page(Some("x"), Some("x"), &[]),
        page(Some("z"), None, &[]),
    ] {
        refuse(&mut a, json!(["reuse", 1, link, bad]));
    }
    let mut drift = last.clone();
    drift[1]["revision"] = "b".repeat(64).into();
    refuse(&mut a, json!(["reuse", 1, link, drift]));
    let end = task(&mut a, json!(["reuse", 1, link, last]))["data"][0].clone();
    assert_eq!(end["state"], "ready");
    refuse(&mut a, json!(["reuse", 1, end["link"], last]));
    assert_eq!(
        task(&mut a, plan(&end["link"]))["data"][0]["pick"],
        json!([6, 148, 24])
    );
    let mut hop = start;
    for i in 0..16 {
        let more = page(
            (i > 0).then(|| i.to_string()).as_deref(),
            Some(&(i + 1).to_string()),
            &[],
        );
        hop = task(&mut a, json!(["reuse", 1, hop["link"], more]))["data"][0].clone();
    }
    assert_eq!(hop["reason"], "scan_cap");
    assert!(hop.get("link").is_none());
}

#[test]
fn policy_product_obeys_limits_and_only_returns_visible_rows() {
    let mut a = fresh();
    let f = fixture();
    let link = opened(&mut a, &f)["link"].clone();
    let p = json!(["product", [2, 76, 95], [0, 149], [3], [23, 24]]);
    let grid = task(&mut a, json!(["reuse", 4, link, p]));
    let mut want = vec![];
    for u in [2, 76, 95] {
        for m in [0, 149] {
            for b in [23, 24] {
                let mut v = f.clone();
                v[2] = json!([u, m, 3, b]);
                let r = reply(&mut fresh(), &v);
                let x = &r["data"][0];
                let row = if x["reason"] == "no_fit" {
                    json!([0, 0, 0, 0])
                } else {
                    json!([
                        x["pick"][0],
                        x["pick"][1],
                        x["pick"][2],
                        if x["state"] == "prepare" { 2 } else { 1 }
                    ])
                };
                want.push(row);
            }
        }
    }
    assert_eq!(grid["data"], json!(want));
    let axis = json!((1..=8).collect::<Vec<_>>());
    let r=a.tool(&json!({"call":"task","args":["reuse",4,link,["product",axis,axis,axis,axis]],"remaining":4096,"take":0}));
    assert_eq!(r["n"], 4096);
    assert!(r.get("data").is_none());
    let end = a.tool(&json!({"get":r["ref"],"from":4095,"take":1,"remaining":4096}));
    assert_eq!(end["data"], json!([[0, 0, 0, 0]]));
    for bad in [
        json!([]),
        json!([[0, 0, 1, 1], [1, 1, 0, 1]]),
        json!([[1, 0, 1, 1048577]]),
        json!(["product", axis, axis, axis, [1, 2, 3, 4, 5, 6, 7, 8, 9]]),
        json!(["product", [], [0], [1], [1]]),
        json!(["product", [0], [0], [1], [0]]),
        json!(["product", [256_000_000_001u64], [0], [1], [1]]),
    ] {
        refuse(&mut a, json!(["reuse", 4, link, bad]));
    }
    assert_eq!(
        task(&mut a, plan(&link))["data"][0]["pick"],
        json!([6, 148, 24])
    );
}

#[test]
fn indexed_review_retains_no_publish_capability() {
    let mut a = fresh();
    let f = fixture();
    let link = opened(&mut a, &f)["link"].clone();
    let view = json!({"revision":"a".repeat(64),"status":"preview","eligible":true,"event_bytes":24,
        "who":"m","day":0,"ids":["c","b"],"sources":["s","s"],"gross":154,"fee":2,"net":152,
        "free":0,"earned":152,"cost":4,"margin":148,"scanned":2});
    let ok = task(&mut a, json!(["reuse", 3, link, f[2], view]));
    let out = &ok["data"][0];
    assert_eq!(out["state"], "review");
    assert!(out.get("next").is_none());
    for k in ["dispatch", "grant", "retry"] {
        assert_eq!(out[k], false);
    }
    for k in view
        .as_object()
        .unwrap()
        .keys()
        .chain([&"ticket".to_string()])
    {
        let mut v = view.clone();
        v[k] = Value::Null;
        refuse(&mut a, json!(["reuse", 3, link, f[2], v]));
    }
    for terms in [
        json!([2, 149, 3, 24]),
        json!([2, 0, 1, 24]),
        json!([3, 0, 3, 24]),
    ] {
        refuse(&mut a, json!(["reuse", 3, link, terms, view]))
    }
}
