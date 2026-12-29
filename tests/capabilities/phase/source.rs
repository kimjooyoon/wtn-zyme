#[test]
fn phase_source_offers_literal_and_folded_receipts_without_inheriting_authority(){
    let mut a=fresh();
    let abi:Value=serde_json::from_str(include_str!("../../../bridge/protocol.json")).unwrap();
    let mut first=Value::Null;
    for (key,name) in [("compile","phase_source"),("host","wtn_phase_source"),("literal","wtn_phase_literal"),("costs","phase_source_costs")]{
        let rows=all(&mut a,json!(["show",name]));
        assert_eq!(rows[0][1],name);
        assert_eq!(abi["matched"]["phase_source"][key],json!(&rows[1..]));
        if key=="compile"{first=rows[2]["example"].clone()}
        if key=="literal"||key=="host"{
            assert_eq!(rows[0][2],"needs_bridge");
            assert!(abi["argv"].as_array().unwrap().contains(&rows[1]["argv"]));
            assert_eq!(rows[1]["dispatch"],false);
        }
        let page=a.tool(&json!({"call":"find","args":["show",name],"tokens":128,"remaining":2048}));
        assert!(page["fault"].is_null(),"{page}");
        assert_ne!(page["data"],json!([]));
    }
    for (source,op) in [(first[3].as_str().unwrap(),141),("phase_counts c9 c8 c7 c6 c5 c4\n",112)]{
        let q=json!([64,140,first[2],source,128]);
        let v=a.request(&q).unwrap();
        assert_eq!(v[4][1],op);
        assert_eq!(v[4][6],false);
        assert_eq!(v[5],false);
        let job=a.tool(&json!({"call":"task","args":["run","phase_source",[q[2],source,128]],"tokens":512,"remaining":8192}));
        assert_eq!(job["data"],json!([v]),"{job}");
        let brief=a.request(&json!([64,140,q[2],source,0])).unwrap();
        assert_eq!(v[4][4],brief[4][4]);
        assert!(brief[4][5].is_null());
    }
    assert!(a.request(&json!([64,140,first[2],"phases c1\nphase_runs c0\n",128])).is_err());
}
