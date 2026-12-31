use super::discovery_admission::original::Original;
use serde_json::{Value, json};
use wtn_zyme::Agent;

const TERMS: [u64;5]=[5,106,106,1,106];
const SCOPE:[u64;3]=[33,47,51];
const ROWS:[[u64;7];3]=[
    [16,20,3,4,90,90,31],
    [16,21,6,4,2,1,31],
    [17,22,6,4,7,7,31],
];

fn project(name:&str, args: &Value) -> Value {
    let data=Agent::preview_task(&json!(name),args).unwrap();
    assert_eq!(data.as_array().unwrap().len(),1);
    assert_eq!(data[0]["authority"],"none");
    assert_eq!(data[0]["dispatch"],false);
    data[0]["preview"].clone()
}

fn reject(name:&str,args:Value) {
    assert!(Agent::preview_task(&json!(name),&args).is_err());
    let mut a=Agent::open(None).unwrap();
    let page=a.tool(&json!({"call":"task","args":["run",name,args],"tokens":512,"remaining":2048}));
    assert!(page.get("fault").is_some() && page.get("data").is_none() && page.get("ref").is_none(),"{page}");
}

#[test]
fn one_slot_replays_the_host_order_across_all_arrivals_and_restarts(){
    let args=json!([SCOPE,TERMS,[],ROWS]);
    let basis=project("discovery_basis",&args);
    assert_eq!(basis[2],json!([90,2,7]));
    let (oracle,totals)=Original::order(&[],TERMS,&ROWS).unwrap();
    assert_eq!(&oracle[..3], &[3,0,2]);
    assert_eq!(totals,[106,6,100]);
    let mut other_first=0;
    for ix in [[0,1,2],[0,2,1],[1,0,2],[1,2,0],[2,0,1],[2,1,0]] {
        let input=ix.map(|i|ROWS[i]);
        let legacy=Original::order(&[],TERMS,&input).unwrap();
        let winner=legacy.0.iter().position(|&c| c==3).unwrap();
        other_first+=usize::from(ix[winner]!=0);
        let request=json!([SCOPE,TERMS,[],input,basis]);
        let expected=json!(["synthetic","302","010",106,6,100,false]);
        assert_eq!(project("discovery_replay",&request),expected);
        let mut a=Agent::open(None).unwrap();
        let reply=a.request(&json!([63,["run","discovery_replay",request],256])).unwrap();
        assert_eq!(reply[1]["data"][0]["preview"],expected);
        assert_eq!(reply[1]["data"][0]["dispatch"],false);
        assert!(reply[1].get("next").is_none());
    }
    assert_eq!(other_first,3);
}

#[test]
fn invalid_rows_never_reserve_and_seen_only_tracks_history_or_previous_success(){
    let mut history=vec![[10,20,2,0]];
    let rows=[
        [11,20,3,4,4,4,31],
        [10,21,3,4,7,7,95],
        [12,21,3,4,9,9,31],
        [13,21,3,4,8,8,31],
        [14,25,7,4,1,1,31],
    ];
    for n in 1..=64 {
        let basis=project("discovery_basis",&json!([SCOPE,TERMS,history,rows]));
        let mut arrived=rows;
        arrived.reverse();
        let result=project("discovery_replay",&json!([SCOPE,TERMS,history,arrived,basis]));
        let (codes,[gross,fee,net])=Original::order(&history,TERMS,&rows).unwrap();
        let text=codes[..rows.len()].iter().map(u8::to_string).collect::<String>();
        let seen=if n==64{"11000"}else{"11010"};
        assert_eq!(result,json!(["synthetic",text,seen,gross,fee,net,false]));
        history.push([n+100,n+200,6,0]);
    }
}

#[test]
fn drift_in_scope_budget_history_or_row_stops_before_projection() {
    let prior=[[41,42,8,0]];
    let original=json!([SCOPE,TERMS,prior,ROWS]);
    let basis=project("discovery_basis",&original);
    let input=json!([SCOPE,TERMS,prior,ROWS,basis]);
    for (axis,n) in [(0,3),(1,5),(2,4),(3,7)]{
        for col in 0..n{
            let mut mutated=input.clone();
            let part=&mut mutated[axis];
            let field=if axis<2{&mut part[col]}else{&mut part[0][col]};
            *field=json!(field.as_u64().unwrap()+1);
            reject("discovery_replay",mutated);
        }
    }
    for i in 0..4 {
        let mut v=input.clone();
        v[4][i]=Value::Null;
        reject("discovery_replay",v);
    }
    for ids in [json!([90,90,7]),json!([90,2]),json!([2,90,7]),json!([90,7,1]),json!([90,2,7,8])] {
        let mut v=input.clone();
        v[4][2]=ids;
        reject("discovery_replay",v);
    }
    for bad in [json!([ROWS[0],ROWS[0]]),json!([[1,2,3,4,0,0,31]]),json!([[1,2,3,4,1,1,128]]),json!([]),json!(vec![ROWS[0];65])] {
        reject("discovery_basis",json!([SCOPE,TERMS,prior,bad]));
        reject("discovery_replay",json!([SCOPE,TERMS,prior,bad,basis]));
    }
    reject("discovery_replay",original);
    reject("discovery_basis",json!([[1,0,3],TERMS,[],ROWS]));
    reject("discovery_basis",json!([SCOPE,TERMS,[prior[0],prior[0]],ROWS]));
}

#[test]
fn full_width_never_truncates_ticket_identity_or_source() {
    let rows=(1..=64u64).map(|i|[i,i+100,i+200,4,u64::MAX-i,u64::MAX-i,31]).collect::<Vec<_>>();
    let scope=[u64::MAX,1,2];
    let terms=[5,106,6784,1,6784];
    let basis=project("discovery_basis",&json!([scope,terms,[],rows]));
    let mut input=rows;
    input.reverse();
    assert_eq!(project("discovery_replay",&json!([scope,terms,[],input,basis])),json!(["synthetic","3".repeat(64),"0".repeat(64),6784,384,6400,false]));
}
