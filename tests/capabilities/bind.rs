use super::fresh;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

fn hash(v: &Value) -> String {
    hex::encode(Sha256::digest(serde_json::to_vec(v).unwrap()))
}

#[test]
fn borrowed_ports_keep_full_canonical_frame_keys_across_aliases() {
    let mut a = fresh();
    let mut run = |args: Value| {
        a.tool(&json!({"call":"task","args":args,"take":64,"remaining":100000,"tokens":4096}))
    };
    for piece in [
        json!(null),
        json!(true),
        json!(u64::MAX),
        json!(-1.25),
        json!({"x":"z\"}\n,","b":[[2],3]}),
        json!([]),
    ] {
        let f = json!([1,1,[["same",{"1":[0,"data",0]},piece],["digest",{"0":[0]}]],[{"0":[1]}]]);
        let call = run(json!(["run",f,[{"data":[piece]}]]));
        assert_eq!(call["data"][0], hash(&json!(true)));
        let edges = run(json!(["edges", call["ref"]]));
        let rows = edges["data"].as_array().unwrap();
        let key = hash(&json!(["same", piece, piece]));
        assert!(rows.contains(&json!(["step", 0, "same", key, hash(&json!(true))])));
        assert!(rows.contains(&json!([
            "step",
            1,
            "digest",
            hash(&json!(["digest", true])),
            hash(&call["data"][0])
        ])));
        let dup = run(json!(["run",call["ref"],[{"data":[piece]}]]));
        let graph = run(json!(["edges", dup["ref"]]));
        assert!(
            graph["data"]
                .as_array()
                .unwrap()
                .contains(&json!(["reuse", 0, call["ref"], 0]))
        );
    }
}

#[test]
fn aliased_inputs_still_pay_each_port_and_output() {
    let expr = json!(["same",{"1":[0]},{"1":[0]}]);
    let spec = json!([1,1,vec![expr;4],[{"0":[0]},{"0":[1]},{"0":[2]},{"0":[3]}]]);
    for n in [131067, 131068, 131069] {
        let mut a = fresh();
        let request = json!({"call":"task","args":["run",spec,["a".repeat(n)]],"remaining":4096});
        for _ in 0..2 {
            let r = a.tool(&request);
            if 8 * (n + 2) + 20 > 1 << 20 {
                assert!(r.get("fault").is_some() && r.get("ref").is_none());
            } else {
                assert_eq!(r["data"], json!([true, true, true, true]));
            }
        }
    }
}
