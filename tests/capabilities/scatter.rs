#[test]
fn discover_and_budget_scatter_without_dispatch(){
    use wtn_zyme::book::scatter::{Map,seal};
    let mut a=fresh();
    let show=all(&mut a,json!(["show","scatter_reads"]));
    let plan=&show[1];
    let host=all(&mut a,json!(["show",plan["host"]]));
    assert_eq!(host[0][2],"needs_bridge");
    assert_eq!(host[1]["compile"],show[0][0]);
    assert_eq!(host[1]["dispatch"],false);
    let abi:Value=serde_json::from_str(include_str!("../../bridge/protocol.json")).unwrap();
    assert!(abi["argv"].as_array().unwrap().contains(&host[1]["argv"]));
    let path=host[1]["schema"].as_str().unwrap().strip_prefix("bridge/protocol.json#").unwrap();
    assert_eq!(abi.pointer(path).unwrap()["max"],plan["max"]);
    let mut q=plan["example"].clone();
    let out=a.request(&q).unwrap();
    assert_eq!(out[2],6);
    assert_eq!(out[3],3);
    assert_eq!(out[7],false);
    let v=a.tool(&json!({"call":"task","args":["run",plan["task"],[q[2],q[3],q[4]]],"tokens":512,"remaining":4096}));
    assert_eq!(v["data"],json!([out]));
    let bytes=hex::decode(out[6].as_str().unwrap()).unwrap();
    assert_eq!(out[4],bytes.len());
    assert_eq!(out[5],hex::encode(seal(&bytes)));
    let map=Map::open(&bytes,&seal(&bytes)).unwrap();
    assert_eq!(map.slots(),&[0,1,0,0,1,2]);
    assert_eq!(map.revision(),&[0xaa;32]);
    for cap in [0,bytes.len()*2-1,bytes.len()*2] {
        q[4]=json!(cap);
        let mut expected=out.clone();
        if cap<bytes.len()*2 {expected[6]=Value::Null;}
        assert_eq!(a.request(&q).unwrap(),expected);
    }
    q[2]=json!("A".repeat(64));
    assert!(a.request(&q).is_err());
}
