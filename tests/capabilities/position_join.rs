use super::*;

fn frame() -> Value {
    let pin = format!("snapshot-{}", "1".repeat(64));
    let paid = json!({"gross":10,"fee":1,"net":9,"free":0,"earned":9,"day":0});
    let hidden = json!({"withheld":"not_paid","bytes":1,"sha256":"f".repeat(64)});
    let names = ["a", "b", "c", "a", "d", "absent"];
    let item = |id: &str, value: Value| json!({"claim":id,"by":"cat","payer":"ann","phase":"paid","paid":paid,"text":value});
    let receipts = json!({"revision":pin,"columns":["gross","fee","net","free","earned","day"],
        "positions":[0,0,0,0,"open",null],"rows":[[10,1,9,0,9,0]]});
    let claims = json!({"revision":pin,"items":[item("a",json!({"hex":"ff"})),item("b",hidden),item("c",json!(0)),item("a",json!(0)),
        {"claim":"d","phase":"open","text":"x"},{"id":"absent","error":"missing"}]});
    json!([64, 111, pin, names, receipts, claims, 262144])
}

#[test]
fn equal_payouts_are_neither_equal_orders_nor_access_nor_use() {
    let mut a = fresh();
    let mut q = frame();
    let y = a.request(&q).unwrap();
    assert_eq!(
        y,
        json!([
            64,
            111,
            q[2],
            [
                [0, 0, 0],
                [1, 0, null],
                [2, 0, 0],
                [0, 0, 0],
                [4, null, 4],
                [5, null, null]
            ],
            false
        ])
    );
    let n = serde_json::to_vec(&y).unwrap().len();
    q[6] = n.into();
    assert_eq!(a.request(&q).unwrap(), y);
    q[6] = (n - 1).into();
    assert!(a.request(&q).is_err());
}

#[test]
fn mixed_pages_and_hidden_or_foreign_aliases_are_refused() {
    let mut a = fresh();
    for (path, bad) in [
        ("/2", json!("snapshot")),
        ("/4/revision", json!(format!("snapshot-{}", "5".repeat(64)))),
        ("/5/revision", json!("latest")),
        ("/4/columns/3", json!("fee")),
        ("/4/rows/0/2", json!(10)),
        ("/4/positions/0", json!(1)),
        ("/4/positions/4", json!(0)),
        ("/4/positions/5", json!("open")),
        ("/5/items/0/claim", json!("b")),
        ("/5/items/1/text/withheld", json!("unknown")),
        ("/5/items/2/text", json!(1)),
        ("/5/items/2/text", json!(4)),
        ("/5/items/3/text", json!(2)),
        ("/5/items/3/payer", json!("bob")),
        ("/5/items/4/phase", json!("missing")),
        ("/5/items/5/id", json!("d")),
    ] {
        let mut q = frame();
        *q.pointer_mut(path).unwrap() = bad;
        assert!(a.request(&q).is_err(), "{path}");
    }
    let mut q = frame();
    q[4]["next_cursor"] = "3".into();
    assert!(a.request(&q).is_err());
    q[4]["next_cursor"] = Value::Null;
    q[5]["next_index"] = 1.into();
    assert!(a.request(&q).is_err());
}

#[test]
fn graph_separates_historical_positions_from_purchase_or_use_authority() {
    let mut a = fresh();
    let rows = all(&mut a, json!(["show", "payout_positions"]));
    assert_eq!(rows[1]["wire"][1], 111);
    assert_eq!(rows[1]["authority"], json!([]));
    assert_eq!(rows[3]["read_grant"], false);
    assert_eq!(rows[3]["use"], "unknown");
    let mut v = frame();
    v[4]["purchase"] = json!({"payment":"unknown"});
    assert!(a.request(&v).is_err());
}
