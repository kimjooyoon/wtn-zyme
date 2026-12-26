use serde_json::{Value, json};
use wtn_zyme::Agent;

#[test]
fn quote_schema_is_spend_presence_and_not_authority() {
    let mut a = Agent::open(None).unwrap();
    let data: Value = serde_json::from_str(include_str!("../ecosystem/protocol.json")).unwrap();
    let names = a.tool(&json!({"q":"quote","tokens":270}))["data"][0]["out"].clone();
    assert_eq!(
        names,
        json!([
            "cost",
            "stake",
            "balance",
            "shortfall",
            "spend.is_some",
            "free",
            "earned"
        ])
    );
    let mut cols = names;
    for i in [5, 6] {
        cols[i] = json!(format!("spend.{}", cols[i].as_str().unwrap()));
    }
    let schema = &data["native"]
        .as_array()
        .unwrap()
        .iter()
        .find(|v| v[0] == 4)
        .unwrap()[2];
    assert_eq!(&cols, schema);
    assert_eq!(
        a.tool(&json!({"q":"ledger","tokens":512}))["data"][0]["out"][0],
        "ok"
    );
    for (has, debt, present) in [(35, 18, 0), (36, 17, 1), (52, 1, 1), (53, 0, 1)] {
        let x = a.tool(&json!({"call":"quote","args":[22,has,[[17,0],[19,1]]]}));
        assert_eq!(x["data"][0][3], debt);
        assert_eq!(x["data"][0][4], present);
    }
    for take in [0, 1] {
        let v = a.tool(&json!({"q":"quote","take":take,"tokens":112,"remaining":4096}));
        let args = if take == 0 {
            json!({"get":v["ref"],"tokens":384})
        } else {
            v["next"].clone()
        };
        assert_eq!(a.tool(&args)["data"][0]["out"][4], "spend.is_some");
    }
}
