use super::*;

fn sample(version: &str, init: bool) -> (Vec<Value>, Vec<Value>) {
    let mut q = vec![];
    let mut a = vec![];
    let mut push = |id: &str, mut result: Value| {
        if version == PROTOCOLS[1] {
            result["resultType"] = json!("complete");
        }
        let method = if id == "init" {
            "initialize"
        } else {
            "tools/call"
        };
        q.push(json!({"jsonrpc":"2.0","id":id,"method":method}));
        a.push(json!({"jsonrpc":"2.0","id":id,"result":result}));
        if id == "init" {
            q.push(json!({"jsonrpc":"2.0","method":"notifications/initialized"}));
        }
    };
    if init {
        push("init", json!({"protocolVersion":version}));
    }
    let stale = json!({"type":"text","text":"ledger_changed"});
    let rejected = json!({"isError":true,"structuredContent":null,"content":[stale]});
    push("stale", rejected);
    for (id, error, body) in [
        ("read", false, json!({"value":"x"})),
        ("hidden", true, json!({"refusal":"not_paid"})),
    ] {
        let text = json!({"type":"text","text":body.to_string()});
        let reply = json!({"isError":error,"structuredContent":body,"content":[text]});
        push(id, reply);
    }
    (q, a)
}

fn checked(v: &str) -> (Vec<Value>, Vec<Value>) {
    let (q, a) = sample(v, v == PROTOCOLS[0]);
    let bodies = results(v, &q, &a).unwrap();
    assert_eq!(bodies.len(), 2);
    assert_eq!(bodies["read"], &json!({"value":"x"}));
    assert_eq!(bodies["hidden"], &json!({"refusal":"not_paid"}));
    (q, a)
}

#[test]
fn initialization_and_reply_order() {
    for v in PROTOCOLS {
        let (q, a) = sample(v, v != PROTOCOLS[0]);
        assert_eq!(results(v, &q, &a).unwrap_err(), "protocol");
        let (q, mut a) = checked(v);
        let n = a.len();
        assert_eq!(results(v, &q, &a[..n - 1]).unwrap_err(), "RPC order");
        a.swap(n - 2, n - 1);
        assert_eq!(results(v, &q, &a).unwrap_err(), "RPC order");
        a.swap(n - 2, n - 1);
        a[n - 1]["error"] = json!({"code":-32603,"message":"error"});
        assert_eq!(results(v, &q, &a).unwrap_err(), "RPC envelope");
    }
    let (q, mut a) = checked(PROTOCOLS[0]);
    a[0]["result"]["protocolVersion"] = json!(PROTOCOLS[1]);
    assert_eq!(results(PROTOCOLS[0], &q, &a).unwrap_err(), "protocol");
}

#[test]
fn stale_revision_requires_unstructured_ledger_change() {
    for v in PROTOCOLS {
        let (q, a) = checked(v);
        for (path, replacement) in [
            ("/isError", json!(false)),
            ("/content/0/text", json!("not_paid")),
            ("/structuredContent", json!({"value":"x"})),
        ] {
            let mut changed = a.clone();
            let stale = &mut changed[a.len() - 3]["result"];
            *stale.pointer_mut(path).unwrap() = replacement;
            assert_eq!(results(v, &q, &changed).unwrap_err(), "stale revision");
        }
    }
}

#[test]
fn contradictory_refusals_and_corrupted_text() {
    for v in PROTOCOLS {
        let (q, a) = checked(v);
        for (offset, path, replacement) in [
            (1, "/isError", json!(false)),
            (2, "/isError", json!(true)),
            (2, "/content/0/text", json!(r#"{"value":"y"}"#)),
            (2, "/content/0/text", json!(r#" {"value":"x"}"#)),
        ] {
            let mut changed = a.clone();
            let body = &mut changed[a.len() - offset]["result"];
            *body.pointer_mut(path).unwrap() = replacement;
            assert_eq!(results(v, &q, &changed).unwrap_err(), "structured replies");
        }
    }
}
