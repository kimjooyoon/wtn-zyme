fn sale_row([both, first, second, neither, unknown, failed, invalid, void]: [u64; 8]) -> Value {
    let partial = first + second;
    let right = both + partial + neither + unknown;
    json!({
        "v":1,"use":"unverified","void":void,"invalid":invalid,"failed":failed,
        "both":both,"partial":partial,"neither":neither,"unknown":unknown,
        "by_sale":[both+first,both+second],"runs":right+failed,"right":right,
        "right_with_read":both
    })
}

#[test]
fn resale_preserves_each_sale_without_promoting_receipts_to_use() {
    let mut a = Agent::open(None).unwrap();
    let empty = sale_row([0; 8]);
    for n in [0, 1, 512, 513] {
        assert_eq!(a.request(&json!([62,17,vec![&empty;n],empty])).is_ok(), n <= 512);
    }
    for b in 0..=8 {
        for x in 0..=8-b {
            for y in 0..=8-b-x {
                let z = 8-b-x-y;
                let l = sale_row([b,x,0,0,2,1,0,0]);
                let r = sale_row([0,0,y,z,0,0,3,4]);
                let total = sale_row([b,x,y,z,2,1,3,4]);
                let req = json!([62,17,[l,r],total]);
                let expected = json!([62,17,2,[b,x,y,z,2],[1,3,4],"unverified",false]);
                assert_eq!(drive(&mut a, req.clone()), expected);
                if x != y {
                    let mut bad = req;
                    bad[3]["by_sale"] = json!([b+y,b+x]);
                    assert!(a.request(&bad).is_err());
                }
            }
        }
    }
}

#[test]
fn resale_rejects_unaccounted_groups_unknown_fields_and_overflow() {
    let mut a = Agent::open(None).unwrap();
    let row = sale_row([1;8]);
    for k in row.as_object().unwrap().keys() {
        let mut bad = row.clone();
        bad.as_object_mut().unwrap().remove(k);
        assert!(a.request(&json!([62,17,[bad],bad])).is_err());
    }
    for (key, v) in [
        ("v",json!(2)), ("use",json!("confirmed")), ("run",json!("private")),
        ("right_with_read",json!(true)), ("by_sale",json!([0,4])),
        ("by_sale",json!([1,2,1])), ("by_sale",json!([u64::MAX,5])),
        ("partial",json!(3)), ("runs",json!(99)), ("unknown",json!(null)),
        ("void",json!(u64::MAX)), ("both",json!(-1)),
    ] {
        let mut bad = row.clone();
        bad[key] = v;
        assert!(a.request(&json!([62,17,[bad],bad])).is_err());
    }
    let high = sale_row([0,0,0,0,0,0,0,u64::MAX]);
    assert!(a.request(&json!([62,17,[high,high],high])).is_err());
    assert!(a.request(&json!([62,17,[],row])).is_err());
}
