use super::*;

#[test]
fn a_matching_digest_cannot_make_a_hidden_paid_delivery_reusable() {
    let key = format!("{}/p", PROTOCOLS[0]);
    let pin = hash(b"synthetic");
    let identity = json!([1, hash(b"\xff")]);
    let hidden = json!([pin, "private", 0]);
    let shown = json!([pin, "bin", 1]);
    let denial = json!({"withheld":"not_paid","bytes":1,"sha256":identity[1]});
    let w = json!({"key":key,"rows":[
        {"id":"private","source":hidden,"phase":"paid","identity":identity,"visible":false,
         "routes":[null,null,["claims",100,["original",denial]]]},
        {"id":"bin","source":shown,"phase":"paid","identity":identity,"visible":true,
         "routes":[null,null,["claims",50,["original",{"hex":"ff"}]]]}
    ]});
    let decisions = [
        json!({"key":format!("{key}/private/read"),"value":[hidden,"withheld"]}),
        json!({"key":format!("{key}/bin/read"),"value":[shown,"equal",identity]}),
    ];
    let jobs = join(&w, &decisions).unwrap();
    assert_eq!(jobs.len(), 1);
    assert_eq!(
        jobs[0]["args"][0],
        json!([decisions[1]["value"], decisions[0]["value"]])
    );
    assert_eq!(jobs[0]["args"][2][0][4], json!(["original", denial]));
    assert_eq!(
        jobs[0]["want"],
        json!({"reusable":[["bin","paid",identity]],"unresolved":["private"]})
    );
    for missing in [&decisions[..1], &decisions[1..]] {
        assert_eq!(join(&w, missing).unwrap_err(), "missing decision");
    }
    let mut wrong = decisions.clone();
    wrong[0]["key"] = json!(format!("{}/maker/private/read", PROTOCOLS[0]));
    assert_eq!(join(&w, &wrong).unwrap_err(), "missing decision");
    wrong[0]["key"] = decisions[1]["key"].clone();
    assert_eq!(join(&w, &wrong).unwrap_err(), "duplicate decision");
}

#[test]
fn a_plan_in_another_protocol_cannot_fill_a_gap() {
    let (ledger, rows) = fixture::build();
    let plans: Vec<_> = plans::setup(&rows, &hash(ledger.as_bytes()))
        .iter()
        .map(|j| json!({"key":j["key"],"value":j["want"]}))
        .collect();
    for version in PROTOCOLS {
        assert!(plans::rpc(version, &plans).is_ok());
        for method in ["read", "reads", "claims"] {
            let mut partial = plans.clone();
            partial.retain(|p| p["key"] != format!("{version}/{method}"));
            assert_eq!(plans::rpc(version, &partial).unwrap_err(), "missing_plan");
        }
    }
}

#[test]
fn report_rejects_duplicate_keys_and_wrong_cohort_order() {
    let (_, mut rows) = fixture::build();
    let mut seen = Vec::new();
    for v in PROTOCOLS {
        for role in ["p", "maker", "anonymous"] {
            for row in &mut rows {
                row["visible"] = json!(role == "maker" || row["payer"] == role);
            }
            seen.push(json!({"key":format!("{v}/{role}"),"rows":rows,"calls":30}));
        }
    }
    let proof = [
        "mode", "bind", "compare", "route", "denials", "changes", "decode", "assemble", "claims",
        "review",
    ]
    .map(|op| json!({"key":op,"op":format!("body_{op}"),"value":[]}));
    assert_eq!(report(&seen, &proof).unwrap()["withheld"], 14);
    let mut repeated = proof.clone();
    repeated[1]["key"] = proof[0]["key"].clone();
    assert_eq!(report(&seen, &repeated).unwrap_err(), "coverage");
    seen.swap(0, 1);
    assert_eq!(report(&seen, &proof).unwrap_err(), "sessions");
}
