use super::*;

const IDS: [&str; 6] = ["private", "bin", "text", "escaped", "invalid", "limit"];

#[test]
fn setup_binds_each_offset_and_mutates_only_one_key_per_rejection() {
    let (ledger, rows) = fixture::build();
    let pin = hash(ledger.as_bytes());
    let pairs: Vec<_> = IDS.into_iter().zip([0, 1, 2, 4, 12, 15]).collect();
    let keys: Vec<_> = pairs.iter().map(|(id, at)| json!([pin, id, at])).collect();
    let mut jobs = Vec::new();
    for v in PROTOCOLS {
        let mut add = |k: &str, op, a, w| jobs.push(job(&format!("{v}/{k}"), op, a, w));
        let mode = |original: bool| json!([[v, original], "read", "body"]);
        add("read", "mode", mode(true), expected(v, "read", json!({})));
        add(
            "hold",
            "mode",
            mode(false),
            json!({"hold":"original_required"}),
        );
        for m in ["reads", "claims"] {
            let mut args = json!([[v, true], m, pin, pairs, keys]);
            let want = expected(v, m, json!({"revision":pin,"ids":IDS}));
            add(m, "bind", args.clone(), want);
            args[4][0] = json!([format!("a{}", &pin[1..]), "private", 0]);
            add(&format!("{m}/stale"), "bind", args.clone(), Value::Null);
            args[4][0] = json!([pin, "private", 1]);
            add(&format!("{m}/offset"), "bind", args, Value::Null);
        }
    }
    assert_eq!(setup(&rows, &pin), jobs);
    assert!(setup(&[], &pin).is_empty());
    assert!(setup(&[json!({"id":"x","at":u64::MAX})], &pin).is_empty());
}

#[test]
fn only_read_routes_survive_both_protocols() {
    let (ledger, rows) = fixture::build();
    let pin = hash(ledger.as_bytes());
    let plans: Vec<_> = setup(&rows, &pin)
        .iter()
        .map(|j| json!({"key":j["key"],"value":j["want"]}))
        .collect();
    for v in ["2025-11-25", "2026-07-28"] {
        let mut want = Vec::new();
        if v == "2025-11-25" {
            want.push(json!({"jsonrpc":"2.0","id":"init","method":"initialize","params":{"protocolVersion":v,"capabilities":{},"clientInfo":{"name":"zyme","version":"1"}}}));
            want.push(json!({"jsonrpc":"2.0","method":"notifications/initialized"}));
        }
        let mut push = |id: &str, name: &str, args: Value| {
            let mut params = json!({"name":name,"arguments":args});
            if v == "2026-07-28" {
                params["_meta"] = json!({"io.modelcontextprotocol/protocolVersion":v,"io.modelcontextprotocol/clientCapabilities":{}});
            }
            want.push(json!({"jsonrpc":"2.0","id":id,"method":"tools/call","params":params}));
        };
        let reads = |ids: &[&str]| json!({"ids":ids,"revision":pin,"original":true});
        let claims =
            |ids: &[&str]| json!({"ids":ids,"revision":pin,"original":true,"include_text":true});
        push("head", "ledger_head", json!({}));
        push("reads", "reads", reads(&IDS));
        push("claims", "claims", claims(&IDS));
        let stale = json!({"ids":IDS,"revision":format!("a{}",&pin[1..]),"original":true});
        let same = json!({"ids":IDS,"revision":pin,"same_text":true,"original":true});
        let legacy = json!({"ids":IDS,"revision":pin,"same_text":true});
        push("stale", "reads", stale);
        push("same", "reads", same);
        push("legacy", "reads", legacy);
        for id in IDS {
            let original = json!({"id":id,"original":true});
            push(&format!("read/{id}"), "read", original);
            push(&format!("display/{id}"), "read", json!({"id":id}));
            push(&format!("reads/{id}"), "reads", reads(&[id]));
            push(&format!("claims/{id}"), "claims", claims(&[id]));
        }
        assert_eq!(rpc(v, &plans).unwrap(), want);
        for m in ["read", "reads", "claims"] {
            let mut bad = plans.clone();
            let key = format!("{v}/{m}");
            let i = bad.iter().position(|p| p["key"] == key).unwrap();
            bad[i]["value"]["method"] = json!("publish_product");
            assert!(rpc(v, &bad).is_err());
            bad.remove(i);
            assert!(rpc(v, &bad).is_err());
        }
    }
}
