use serde_json::{Value, json};
use wtn_zyme::Agent;

#[test]
fn discovery_and_reuse_require_review_of_the_exact_frame() {
    let mut a = Agent::open(None).unwrap();
    for id in [600, 601, 603] {
        let page = a.tool(&json!({"call":"find","args":["show",id],"remaining":8192}));
        assert!(page["next"].is_null(), "{page}");
        assert_eq!(page["data"][0][0], id);
        for field in ["grant", "dispatch", "retry"] {
            assert_eq!(page["data"][1][field], false);
        }
    }
    let rev = "00".repeat(32);
    let writes = json!([3, 2, [[2, 11, 0, 20]], [[2, 11, 0, 20]]]);
    let reads = json!([2, 3, [[11, 65535], [4]]]);
    let grant = json!([5, 4, 11, 60, 61, 90, 91, 40, 20, 2]);
    let view = |v: Value| json!([64, 79, rev, writes, reads, v]);
    let raw = a.request(&view(Value::Null)).unwrap();
    assert!(raw[4].is_null());
    assert_eq!(raw[3], json!([5, 4, 11, 0, 0, 0, 0, 40, 20, 2]));
    let task = |name: &str, args: Value| json!([63, ["run", name, args]]);
    let result = a
        .request(&task("program_scope", json!([rev, writes, reads, grant])))
        .unwrap();
    let id = &result[1]["ref"];
    let reviewed = &result[1]["data"][0];
    assert_eq!(reviewed[4], 0, "{result}");
    let cmd =
        json!([63,["scoped","checked_program",[{"2":[id,0]},rev,writes,reads,grant],[[0,[id,0]]]]]);
    let frame = a.request(&cmd).unwrap();
    assert_eq!(
        frame[1]["data"][0],
        a.request(&json!([64, 78, rev, writes, reads])).unwrap(),
        "{frame}"
    );
    for v in [Value::Null, json!([5, 4, 11, 60, 61, 90, 91, 39, 20, 2])] {
        let report = a.request(&view(v.clone())).unwrap();
        let ask = task("checked_program", json!([report, rev, writes, reads, v]));
        assert_eq!(a.request(&ask).unwrap()[1]["fault"], "integrity");
    }
    for v in [
        json!([]),
        json!([5, 4, 11, 0, 0, 0, 0, 40, 20, 2, 0]),
        json!([512, 4, 11, 0, 0, 0, 0, 40, 20, 2]),
        json!([5, 11, 4, 0, 0, 0, 0, 40, 20, 2]),
    ] {
        assert!(a.request(&view(v)).is_err());
    }
}
