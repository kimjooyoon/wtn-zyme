use super::*;

fn sample() -> Value {
    let (ledger, mut rows) = fixture::build();
    let pin = hash(ledger.as_bytes());
    rows.truncate(3);
    for r in &mut rows {
        let visible = r["payer"] == "p";
        let (one, batch, view) = match r["id"].as_str().unwrap() {
            "bin" => (json!({"hex":"ff"}), json!({"hex":"ff"}), json!("ff")),
            "text" => (json!("ff"), json!("ff"), json!("ff")),
            "private" => {
                let denied =
                    json!({"refusal":"not_paid","bytes":1,"sha256":r["sha"],"message":"held"});
                let body = json!({"withheld":"not_paid","bytes":1,"sha256":r["sha"]});
                (denied.clone(), body, denied)
            }
            _ => unreachable!(),
        };
        r["source"] = json!([pin, r["id"], r["at"]]);
        r["identity"] = json!([r["size"], r["sha"]]);
        r["visible"] = json!(visible);
        r["view"] = json!(["display", view]);
        r["routes"] = json!([
            ["read", 32, ["original", one]],
            ["reads", 160, ["original", batch]],
            ["claims", 240, ["original", batch]]
        ]);
    }
    json!({"key":"s","peer":[PROTOCOLS[1],true],"pin":pin,"rows":rows})
}

fn get<'a>(jobs: &'a [Value], key: &str) -> &'a Value {
    jobs.iter().find(|j| j["key"] == key).unwrap()
}

#[test]
fn identical_bytes_do_not_transfer_scope_in_either_order() {
    let mut w = sample();
    let private = w["rows"][0]["source"].clone();
    assert_eq!(w["rows"][0]["identity"], w["rows"][1]["identity"]);
    for _ in 0..2 {
        let jobs = compare(&w).unwrap();
        let held = get(&jobs, "s/private/route/read");
        let options = &held["args"][5];
        let methods = [0usize, 1, 2].map(|i| options[i][0].as_str().unwrap());
        assert_eq!(methods, ["claims", "reads", "read"]);
        let read = get(&jobs, "s/private/read");
        assert_eq!(read["want"], json!([private, "withheld"]));
        for method in ["read", "reads", "claims"] {
            let key = format!("s/private/route/{method}");
            assert_eq!(get(&jobs, &key)["want"], json!({"hold":"missing_scope"}));
        }
        let preview = &get(&jobs, "s/bin/route/read")["want"];
        assert_eq!(preview["method"], "read");
        let forged =
            json!([52,{"n":1,"data":[{"authority":"none","dispatch":false,"preview":preview}]}]);
        assert!(verify::verify(std::slice::from_ref(held), &[forged]).is_err());
        let change = &get(&jobs, "s/changes")["want"];
        assert_eq!(change["mismatches"], json!([["bin", 1, 2]]));
        assert_eq!(change["unresolved"], json!(["private"]));
        w["rows"].as_array_mut().unwrap().reverse();
    }
}

#[test]
fn binary_original_and_identical_display_are_distinct() {
    let w = sample();
    let jobs = compare(&w).unwrap();
    let bin = &w["rows"][1]["source"];
    let text = &w["rows"][2]["identity"];
    let read = get(&jobs, "s/bin/read");
    let view = get(&jobs, "s/bin/display");
    let other = get(&jobs, "s/bin/collision");
    let route = get(&jobs, "s/bin/collision-route");
    assert_eq!(read["args"][2], json!(["original",{"hex":"ff"}]));
    assert_eq!(view["args"][2], json!(["display", "ff"]));
    assert_eq!(view["want"], json!([bin, "original_read_needed"]));
    assert_eq!(other["args"][2], json!(["original", "ff"]));
    assert_eq!(other["want"], json!([bin, "different", text]));
    assert_eq!(route["want"], json!({"hold":"no_exact_route"}));
}

#[test]
fn unknown_scope_never_requests_delivery() {
    let mut w = sample();
    let jobs = compare(&w).unwrap();
    for key in ["s/denials/0", "s/denials/1"] {
        let want = &get(&jobs, key)["want"];
        assert_eq!(want, &json!({"reasons":["missing_scope"],"requests":[]}));
    }
    w["rows"][1].as_object_mut().unwrap().remove("visible");
    assert_eq!(compare(&w), Err("visible"));
}
