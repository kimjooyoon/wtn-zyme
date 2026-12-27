use super::*;

fn preview(c: &mut Channel, name: &str, args: Value) -> Value {
    let mut row = task(c, name, args);
    assert_eq!(row["authority"], "none");
    assert_eq!(row["dispatch"], false);
    row["preview"].take()
}

fn slots(rows: &Value, claims: bool) -> Value {
    let mut refs = vec![];
    for (i, r) in rows.as_array().unwrap().iter().enumerate() {
        let v = if claims { &r["text"] } else { r };
        if v["withheld"] == "not_paid" {
            assert!(v.get("hex").is_none());
            refs.push(Value::Null);
        } else if v == "A" {
            refs.push(json!(i));
        } else {
            let n = v.as_u64().unwrap() as usize;
            assert!(n < i && refs[n] == n);
            refs.push(json!(n));
        }
    }
    assert_eq!(refs.len(), 3);
    json!(refs)
}

fn grants(who: u64, present: bool) -> Value {
    if who == 3 && present {
        json!([[11, 80, 6, 1, 3, 11]])
    } else {
        json!([])
    }
}

fn pair(c: &mut Channel, bin: &Path, actor: u64, old: bool) -> Value {
    let stage = host::Stage::new();
    let root = stage.dir("visibility");
    let who = ["", "ann", "cat", "bob", "judge"][actor as usize];
    let hash = sha(b"A");
    let order = "offer n.s ann 10 bob\n";
    let cancel = "cancel n.s ann\n";
    let needs = "need n by ann wants summary\nproduct t by cat gives table cost=10\nproduct s by bob takes table gives summary cost=10\n";
    let history = format!(
        "deposit ann 1000\ndeposit bob 1000\ndeposit cat 500\noffer n.t ann 10 sha256-{hash}\nprove n.t cat 41\noffer own bob 10 sha256-{hash}\nreuse own cat n.t\n{}",
        if old { order } else { "" }
    );
    quotes::prepare(&root, needs, &history);
    let market = Market { bin, root: &root };
    let mut client = if actor == 0 {
        market.open(&[])
    } else {
        market.open(&["--as", who])
    };
    let mut q = json!({"ids":["own","n.t","n.t"],"same_text":true,"revision":"snapshot"});
    let pin = json!([9, 5, actor, 1]);
    let orders = json!([
        [10, 0, 3, 2, 8, 0],
        [11, 6, 1, 2, 8, 0],
        [11, 6, 1, 2, 8, 0]
    ]);
    let before = grants(actor, old);
    let planned = preview(c, "reader_recheck", json!([pin, orders, before]));
    assert_eq!(
        planned,
        json!([1, if old && actor == 3 { vec![11] } else { vec![] }])
    );
    let mut stages = vec![];
    let delta = if old { cancel } else { order };
    for (i, method) in ["reads", "reads", "claims"].into_iter().enumerate() {
        if i == 1 {
            quotes::unchanged(&root, needs, &history);
            fs::OpenOptions::new()
                .append(true)
                .open(root.join("market.deals"))
                .unwrap()
                .write_all(delta.as_bytes())
                .unwrap();
        }
        if i == 2 {
            q["include_text"] = json!(true);
        }
        let reply = Market::call(&mut client, i as u64 + 1, method, &q);
        let page = &reply["structuredContent"];
        if i == 0 {
            assert!(page["revision"].as_str().unwrap().starts_with("snapshot-"));
            q["revision"] = page["revision"].clone();
        } else {
            assert_eq!(page["revision"], q["revision"]);
        }
        let rows = slots(&page["items"], i == 2);
        let stamp = json!([9, 5, actor, if i == 0 { 1 } else { 2 }]);
        let live = grants(actor, if i == 0 { old } else { !old });
        let projected = preview(
            c,
            "reader_slots",
            json!([pin, orders, before, stamp, live, stamp, [10, 11]]),
        );
        assert_eq!(projected, rows, "{actor} {old} {method}");
        let denied = preview(
            c,
            "reader_slots",
            json!([pin, orders, before, stamp, live, stamp, []]),
        );
        assert_eq!(denied, json!([null, null, null]));
        stages.push(rows);
    }
    client.finish();
    quotes::unchanged(&root, needs, &(history + delta));
    json!([actor, old, stages])
}

pub(super) fn check(c: &mut Channel, bin: &Path) -> Value {
    let mut cases = vec![];
    let mut mask = String::new();
    for actor in 0..5 {
        for prior in [false, true] {
            cases.push(pair(c, bin, actor, prior));
        }
        for b in 0u32..32 {
            let p = json!([8, 3, actor, 1]);
            let head = json!([8, 3, actor, 2]);
            let now = json!([8, 3, actor, if b & 4 == 0 { 2 } else { 3 }]);
            let visible = if b & 16 == 0 { vec![] } else { vec![11] };
            let want = if b & 8 == 0 { 14 } else { 15 };
            let view = preview(
                c,
                "reader_effects",
                json!([
                    p,
                    [[11, 6, 1, 2, 8, 0]],
                    grants(actor, b & 1 != 0),
                    head,
                    grants(actor, b & 2 != 0),
                    now,
                    visible,
                    want
                ]),
            );
            let n = view[0][1].as_u64().unwrap();
            assert!(n <= 1);
            assert_eq!(view, json!([[11, n, want - n]]));
            mask.push(if n == 1 { '1' } else { '0' });
        }
    }
    json!({"pages":cases,"trace":mask})
}
