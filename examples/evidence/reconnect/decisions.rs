use super::{Channel, Value, json, sha, task};

const CUTS: [&str; 5] = [
    "unknown",
    "before_append",
    "after_append",
    "after_commit",
    "retry",
];
const OPS: [&str; 4] = ["buy", "commit_exact", "reuse_exact", "commit_group"];

pub(super) fn check(c: &mut Channel) -> Value {
    let replies = [
        Value::Null,
        json!({"outcome":"unknown","retry":false}),
        json!({"status":"revision_uncertain","next":"buy"}),
        json!({"status":"durability_uncertain","actions":[{"name":"commit_exact"}]}),
        json!({"status":"paid"}),
        json!({"retry":true}),
    ];
    let h = json!([sha(b"market-one"), "a"]);
    let rows = ["offer j a 2 b", "# omit", "offer k a 3 b"];
    let digest = sha(format!("wtn quote v2\n0\n{}", rows.join("\n")).as_bytes());
    let mut trace = String::new();
    for (kind, op) in OPS.iter().enumerate() {
        let ids = json!(["j", "k"]);
        let (review, expected) = if kind == 0 {
            let input = json!([op,{"payer":"a","offers":rows,"cost":5,"shortfall":0,"refused":null,
            "spend":{"free":0,"earned":5},"quote_id":digest}]);
            let target = json!({"name":"receipts","arguments":{"ids":ids,
                "purchase":{"v":1,"offers":rows,"quote_id":digest,"free":0}}});
            (input, target)
        } else {
            let cost = if kind == 3 {
                json!([{"count":1,"cost":1},{"count":1,"cost":2}])
            } else {
                json!(3)
            };
            let target = json!({"name":"earnings","arguments":{"who":"a","cost":cost,"ids":ids,"summary":true,"revision":"latest"}});
            (json!([op, ids, cost]), target)
        };
        let pin = task(c, "save_review", json!([h, review]));
        assert_eq!(pin[3], 2);
        let mut altered = pin.clone();
        altered[2] = sha(b"stale").into();
        let contexts = [
            (&h, &pin, *op),
            (&json!([sha(b"market-two"), "a"]), &pin, *op),
            (&json!([h[0], "b"]), &pin, *op),
            (&h, &altered, *op),
            (&h, &pin, OPS[(kind + 1) % 4]),
        ];
        let mut wrong = expected.clone();
        wrong["arguments"]["ids"] = json!(["j"]);
        let mixed = json!([{"name":"buy"},wrong,expected,expected,{"name":"commit_group"}]);
        let unsafe_only = json!([wrong,{"name":"buy"},{"name":"commit_exact"}]);
        for (host, ticket, seen) in contexts {
            for cut in CUTS {
                for reply in &replies {
                    let obs = json!([seen, cut, reply]);
                    for actions in [None, Some(&mixed), Some(&unsafe_only)] {
                        let mut args = json!([host, review, ticket, obs]);
                        let op = if let Some(actions) = actions {
                            args.as_array_mut().unwrap().push(actions.clone());
                            "safe_followups"
                        } else {
                            "recover_read"
                        };
                        let answer = task(c, op, args);
                        let request = &answer["read"];
                        assert_eq!(
                            answer,
                            json!({"payment":"unknown","retry":false,"dispatch":false,"read":request})
                        );
                        trace.push(if request.is_null() {
                            '0'
                        } else {
                            assert_eq!(request, &expected);
                            match request["name"].as_str() {
                                Some("receipts") => '1',
                                Some("earnings") => '2',
                                _ => panic!(),
                            }
                        });
                    }
                }
            }
        }
    }
    json!({"shape":[OPS.len(),5,CUTS.len(),replies.len(),3],"trace":trace})
}
