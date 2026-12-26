use super::{all, fresh};
use serde_json::{Value, json};
use wtn_zyme::Agent;

fn grant() -> Value {
    json!([
        ["m", "s", "latest"],
        ["a123456789012", "b", "c"],
        [2, 100, 3, 24],
        []
    ])
}

fn page(cursor: Option<&str>, next: Option<&str>, items: &[(&str, u64)]) -> Value {
    let rev = "a".repeat(64);
    let mut args = json!({"who":"m","source":"s","limit":64,"revision":"latest"});
    if let Some(cursor) = cursor {
        args["cursor"] = cursor.into();
        args["revision"] = rev.clone().into();
    }
    let n = items.len() as u64;
    let sum = items.iter().map(|x| x.1).sum::<u64>();
    let rows: Vec<_> = items
        .iter()
        .map(|&(id, g)| json!({"id":id,"gross":g+1,"fee":1,"earned":g,"net":g}))
        .collect();
    json!([args,{"who":"m","source":"s","day":0,"revision":rev,"items":rows,
        "gross":sum+n,"earned":sum,"net":sum,"fee":n,"skipped_programs":0,"scanned":n,"next_cursor":next}])
}

fn reply(a: &mut Agent, input: &Value) -> Value {
    let name = if input.as_array().unwrap().len() == 4 {
        "fit_reuse"
    } else {
        "check_reuse"
    };
    a.tool(&json!({"call":"task","args":["run",name,input],"remaining":65536,"tokens":2048}))
}

fn fixture() -> Value {
    let mut v = grant();
    v[3] = json!([page(
        None,
        None,
        &[
            ("outside", 300),
            ("a123456789012", 95),
            ("b", 76),
            ("c", 76)
        ]
    )]);
    v
}

#[test]
fn fit_stays_inside_the_allowlist_and_is_discoverable() {
    let mut a = fresh();
    for id in [610, 611, 614] {
        let r = fresh().request(&json!([56, ["show", id]])).unwrap();
        assert_eq!(r[1]["data"].as_array().unwrap().len(), 2, "{r}");
    }
    for (id, key) in [(610, "fit_reuse"), (611, "check_reuse")] {
        let rows = all(&mut a, json!(["show", id]));
        assert_eq!(rows[0][1], key);
        for field in ["grant", "retry", "dispatch"] {
            assert_eq!(rows[1][field], false);
        }
    }
    let mut f = fixture();
    let first = fresh()
        .request(&json!([63, ["run", "fit_reuse", f]]))
        .unwrap();
    let p = &first[1]["data"][0];
    assert_eq!(p["pick"], json!([6, 148, 24]), "{first}");
    assert_eq!(p["next"]["arguments"]["candidates"], json!(["b", "c"]));
    assert_eq!(p["next"]["arguments"]["if_revision"], "a".repeat(64));
    assert_eq!(p["next"]["arguments"]["prepare"], true);
    assert!(p["next"]["arguments"].get("commit_revision").is_none());
    f[2][1] = 149.into();
    let r = reply(&mut a, &f);
    assert_eq!(r["data"][0]["reason"], "min_margin");
    assert_eq!(r["data"][0]["pick"], json!([6, 148, 24]));
    assert!(r["data"][0].get("next").is_none());
    f[1] = json!(["absent"]);
    assert_eq!(reply(&mut a, &f)["data"][0]["reason"], "no_fit");
    for ids in [
        json!([]),
        json!(["s"]),
        json!(["b", "b"]),
        json!(["bad id"]),
        json!(["a", "b", "c", "d", "e", "f", "g", "h", "i"]),
    ] {
        f[1] = ids;
        assert!(reply(&mut a, &f).get("fault").is_some());
    }
}

#[test]
fn tied_masks_use_the_original_lsb_and_the_byte_budget_is_utf8() {
    let mut a = fresh();
    let mut f = grant();
    f[1] = json!(["123", "a", "b", "\u{ac00}"]);
    f[2] = json!([2, 0, 1, 14]);
    f[3] = json!([page(
        None,
        None,
        &[("b", 7), ("\u{ac00}", 7), ("a", 7), ("123", 7)]
    )]);
    assert_eq!(reply(&mut a, &f)["data"][0]["pick"], json!([2, 5, 12]));
    f[1] = json!(["\u{ac00}", "123"]);
    assert_eq!(reply(&mut a, &f)["data"][0]["pick"], json!([1, 5, 14]));
    f[2][3] = 13.into();
    assert_eq!(reply(&mut a, &f)["data"][0]["reason"], "no_fit");
    f[2] = json!([7, 0, 1, 14]);
    assert_eq!(reply(&mut a, &f)["data"][0]["reason"], "no_fit");
}

#[test]
fn pages_require_a_complete_chain_at_the_same_revision() {
    let mut a = fresh();
    let mut f = grant();
    let first = page(None, Some("x"), &[]);
    let last = page(Some("x"), None, &[("b", 76), ("c", 76)]);
    assert_eq!(reply(&mut a, &f)["data"][0]["next"]["arguments"], first[0]);
    f[3] = json!([first]);
    let step = reply(&mut a, &f);
    assert_eq!(step["data"][0]["next"]["arguments"], last[0]);
    assert_eq!(step["data"][0]["state"], "read");
    f[3] = json!([first, last]);
    assert_eq!(reply(&mut a, &f)["data"][0]["pick"], json!([6, 148, 24]));
    for (at, v) in [
        ("/3/1/0/cursor", json!("z")),
        ("/3/1/0/revision", json!("latest")),
        ("/3/1/1/next_cursor", json!("x")),
        ("/3/1/1/revision", json!("b".repeat(64))),
        ("/3/1/1/gross", json!(0)),
        ("/3/1/1/day", json!(1)),
        ("/3/1/1/who", json!("other")),
        ("/3/1/1/source", json!("other")),
        ("/3/1/1/items/0/id", json!("c")),
        ("/3/1/1/items/0/net", json!(91)),
        ("/3/1/1/items/1/earned", json!(77)),
        ("/3/0/1/next_cursor", Value::Null),
        ("/3/1/0", json!({})),
    ] {
        let mut wrong = f.clone();
        *wrong.pointer_mut(at).unwrap() = v;
        assert!(reply(&mut a, &wrong).get("fault").is_some(), "{at}");
    }
    f[3] = json!(
        (0..16)
            .map(|i| page(
                (i > 0).then(|| i.to_string()).as_deref(),
                Some(&(i + 1).to_string()),
                &[]
            ))
            .collect::<Vec<_>>()
    );
    assert_eq!(reply(&mut a, &f)["data"][0]["reason"], "scan_cap");
}

#[test]
fn review_rejects_mismatched_replies_and_never_relays_a_ticket() {
    let mut a = fresh();
    let mut f = fixture();
    let view = json!({"revision":"a".repeat(64),"status":"preview","eligible":true,"event_bytes":24,
        "who":"m","day":0,"ids":["c","b"],"sources":["s","s"],"gross":154,"fee":2,"net":152,
        "free":0,"earned":152,"cost":4,"margin":148,"scanned":2});
    f.as_array_mut().unwrap().push(view.clone());
    let r = reply(&mut a, &f);
    let x = &r["data"][0];
    assert_eq!(x["state"], "review", "{r}");
    for k in ["dispatch", "grant", "retry"] {
        assert_eq!(x[k], false);
    }
    assert!(x.get("next").is_none());
    for k in view.as_object().unwrap().keys() {
        let mut bad = f.clone();
        bad[4].as_object_mut().unwrap().remove(k);
        assert!(reply(&mut a, &bad).get("fault").is_some(), "{k}");
    }
    for (k, value) in [
        ("ids", json!(["b", "b"])),
        ("sources", json!(["s", "other"])),
        ("ticket", json!("forbidden")),
        ("next_event_bytes", json!(12)),
        ("revision", json!("b".repeat(64))),
    ] {
        let mut bad = f.clone();
        bad[4][k] = value;
        assert!(reply(&mut a, &bad).get("fault").is_some(), "{k}");
    }
}

#[path = "reuse/index.rs"]
mod index;
#[path = "reuse/probe.rs"]
mod probe;
