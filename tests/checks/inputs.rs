fn paid_frame() -> Value {
    let x = format!("sha256-{}", "ab".repeat(32));
    let y = format!("check-{}", "ef".repeat(32));
    json!([66,2,"17".repeat(32),[
        ["p", 9, x, x, false],
        ["a", 9, y, x, true],
        ["b", 9, y, x, true],
        ["c", 12, x, null, true],
        ["c", 12, y, null, true]
    ],null])
}

#[test]
fn input_review_series_matches_expansion_for_each_grant_and_all_verdicts() {
    let mut a=Agent::open(None).unwrap();
    let sample=paid_frame();
    let scope=&sample[2];
    let want=&sample[3][1][2];
    let prior=&sample[3][0][2];
    for mask in 0..256 {
        let mut packed=json!([66,2,scope,[8,"p",9,want,prior,format!("{mask:02x}")],null]);
        let rows=(0..8).map(|i|json!([format!("p{i}"),9,want,prior,mask & (1<<i) != 0])).collect::<Vec<_>>();
        let mut raw=json!([66,2,scope,rows,null]);
        let p=drive(&mut a,packed.clone());
        let r=drive(&mut a,raw.clone());
        assert_eq!(p[2],r[2]);
        assert_eq!(p[4],r[4]);
        assert_eq!(json!(vec![p[3].clone();8]),r[3]);
        if mask==255 {
            for value in [json!(true),json!(false),Value::Null] {
                raw[4]=json!([r[5],[[0,value]]]);
                packed[4]=json!([p[5],[[0,value]]]);
                let expanded=drive(&mut a,raw.clone());
                let small=drive(&mut a,packed.clone());
                assert_eq!(small[2],expanded[2]);
                assert_eq!(expanded[3],json!(vec![small[3].clone();8]));
                packed[4]=raw[4].clone();
                assert!(a.request(&packed).is_err());
            }
        }
    }
    for (n,bytes) in [(1,"ff"),(7,"80"),(9,"ff"),(1,"0001"),(0,"00"),(257,"00")] {
        assert!(a.request(&json!([66,2,scope,[n,"p",9,want,prior,bytes],null])).is_err());
    }
    let granted=drive(&mut a,json!([66,2,scope,[256,"p",9,prior,prior,"00".repeat(32)],null]));
    assert_eq!(granted[2],json!([true,null,false,false]));
    assert_eq!(granted[4],json!([]));
}

#[test]
fn input_route_requires_two_wins_including_tail_memory_and_transfer_cost() {
    let mut a=Agent::open(None).unwrap();
    let base=json!([100,200,300,400]);
    let trial=json!([97,206,309,388]);
    let pair=json!([base,trial]);
    let frame=json!([67,2,["aa".repeat(32),"bb".repeat(32),"cc".repeat(32),256],[pair,pair]]);
    let answer=drive(&mut a,frame.clone());
    assert_eq!(task(&mut a,json!(["run","input_route",[frame[2],frame[3]]]))["data"],json!([answer]));
    assert_eq!(answer[2],1);
    assert_eq!(answer[5],false);
    for k in 0..4 {
        let mut bad=frame.clone();
        bad[3][1][1][k]=json!(trial[k].as_u64().unwrap()+1);
        if k==3 {
            assert!(a.request(&bad).is_err());
            bad[3][0][1][k]=bad[3][1][1][k].clone();
        }
        assert_eq!(drive(&mut a,bad)[2],0);
    }
}

#[test]
fn input_review_only_coalesces_the_same_authorized_source_and_predicate() {
    let mut a = Agent::open(None).unwrap();
    let mut frame = paid_frame();
    let plan = drive(&mut a, frame.clone());
    assert_eq!(plan[2], json!([false,1,false,false]));
    assert_eq!(plan[3], json!([0,4,4,4,4]));
    assert_eq!(plan[4], json!([1,3,4]));
    assert_eq!(task(&mut a,json!(["run","input_review",&frame.as_array().unwrap()[2..]]))["data"],json!([plan]));
    for (result,status,ready) in [(json!(true),1,true),(json!(false),2,false),(Value::Null,3,false)] {
        frame[4] = json!([plan[5], [[1,result],[3,true],[4,true]]]);
        let review = drive(&mut a,frame.clone());
        assert_eq!(review[2],json!([ready,(!ready).then_some(1),false,false]));
        assert_eq!(review[3],json!([0,status,status,1,1]));
        assert_eq!(review[4],json!([]));
        assert_eq!(review[5],plan[5]);
    }
    for wrong in [json!([[1,true]]),json!([[3,true],[1,true],[4,true]]),json!([[1,true],[3,1],[4,true]]),json!([[1,true],[3,true],[3,true]])] {
        frame[4][1] = wrong;
        assert!(a.request(&frame).is_err());
    }
    frame[4][1] = json!([[1,true],[3,true],[4,true]]);
    for (path,change) in [
        ("/2",json!("12".repeat(32))),
        ("/3/1/0",json!("someone_else")),
        ("/3/1/1",json!(42)),
        ("/3/1/2",frame[3][0][2].clone()),
        ("/3/1/4",json!(false)),
    ] {
        let mut different = frame.clone();
        *different.pointer_mut(path).unwrap() = change;
        assert!(a.request(&different).is_err());
    }
}

#[test]
fn input_review_fails_closed_before_any_probes() {
    let mut a = Agent::open(None).unwrap();
    let mut frame = paid_frame();
    frame[3][2][4] = false.into();
    let refused = drive(&mut a,frame.clone());
    assert_eq!(refused[2],json!([false,2,false,false]));
    assert_eq!(refused[3],json!([0,3,3,3,3]));
    assert_eq!(refused[4],json!([]));
    frame[3][2] = json!(["b",null,frame[3][2][2],null,false]);
    let missing=drive(&mut a,frame.clone());
    assert_eq!(missing[2],refused[2]);
    assert_ne!(missing[5],refused[5]);
    frame[3][2][4]=true.into();
    assert!(a.request(&frame).is_err());
    for (path,change) in [
        ("/3",json!([])),
        ("/3/1/0",json!("p")),
        ("/3/1/2",json!("check-1")),
        ("/3/1/3",json!("sha256")),
        ("/3/3/1",json!(-1)),
        ("/3/3/4",json!(false)),
    ] {
        let mut different=paid_frame();
        *different.pointer_mut(path).unwrap()=change;
        assert!(a.request(&different).is_err());
    }
    let mut frame=paid_frame();
    frame[3]=json!(vec![frame[3][1].clone();256]);
    assert_eq!(drive(&mut a,frame.clone())[4],json!([0]));
    frame[3].as_array_mut().unwrap().push(Value::Null);
    assert!(a.request(&frame).is_err());
}
