use super::*;
use sha2::{Digest, Sha256};

fn probe(a: &mut Agent, rows: &Value) -> Value {
    let plain = json!([71, rows]);
    let answer = serde_json::to_vec(&a.request(&plain).unwrap()).unwrap();
    let baseline = Agent::pack_columns(rows, usize::MAX).unwrap();
    let best = Agent::pack_indexed(rows, usize::MAX).unwrap();
    for (arm, old) in [(false, &baseline), (true, &best)] {
        let (step, program, want) = Agent::compile_previews(rows, arm).unwrap();
        assert_eq!(step as u64, old[2][0]);
        assert_eq!(program, serde_json::to_vec(&old[3]).unwrap());
        assert_eq!(want, answer);
    }
    let mut req = json!([64, 116, rows, 0, 0]);
    let info = a.request(&req).unwrap();
    assert_eq!(info[5], false);
    assert!(info[4].is_null());
    let code = serde_json::to_vec(&best[3]).unwrap();
    let digest = |s: &[u8]| hex::encode(Sha256::digest(s));
    assert_eq!(info[2], json!([best[2][0], code.len(), answer.len()]));
    assert_eq!(info[3], json!([digest(&code), digest(&answer)]));
    req[3] = code.len().into();
    req[4] = answer.len().into();
    let v = a.request(&req).unwrap();
    assert_eq!(v[4], best[3]);
    assert_eq!(a.request(&v[4]), a.request(&plain));
    for i in 3..=4 {
        let mut low = req.clone();
        low[i] = (low[i].as_u64().unwrap() - 1).into();
        assert_eq!(a.request(&low).unwrap(), info);
    }
    v[4].clone()
}

#[test]
fn compiled_program_honors_both_bounds_and_matches_every_byte() {
    let mut a = fresh();
    let info = all(&mut a, json!(["show", "checked_plan"]));
    let route = all(&mut a, json!(["show", info[1]["costs"]]));
    assert_eq!(route[1]["query"], json!(["work", "optimize"]));
    assert_eq!(route[1]["promote"], false);
    let q = &info[2]["example"];
    assert_eq!(a.request(q).unwrap()[4][1], 109);
    assert_eq!(probe(&mut a, &q[2])[1], 109);
    let row = json!(["body_mode", [["2025-11-25", true], "read", "body"]]);
    assert_eq!(probe(&mut a, &json!([row]))[0], 71);
    assert_eq!(probe(&mut a, &json!(vec![row; 512]))[1], 106);
}

#[test]
fn no_mixed_actions_handles_or_partial_programs() {
    let mut a = fresh();
    let row = json!(["body_mode", [["2025-11-25", true], "read", "body"]]);
    let wrong = json!(["body_mode",[["2025-11-25",true],"read",{"2":[0]}]]);
    for rows in [
        json!([]),
        json!([row, wrong]),
        json!([row, ["reset", []]]),
        json!([row, ["body_mode", []]]),
        json!([["commit_events", []]]),
        json!([["pay", []]]),
        json!(vec![row.clone(); 513]),
    ] {
        assert!(a.request(&json!([64, 116, rows, 262208, 262144])).is_err());
    }
    for (x, y) in [(262209, 0), (0, 262145), (-1, 96), (9, -1)] {
        assert!(a.request(&json!([64, 116, [row], x, y])).is_err());
    }
}

#[path = "group.rs"]
mod group;

#[path = "window.rs"]
mod window;
