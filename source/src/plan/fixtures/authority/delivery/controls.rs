use super::{MCP, METHODS, Probe, Task, Value, identity, json, original, plan, sha};

const MODE: Task = Task(
    "wtn-zyme#delivery_octets.reply_mode_negotiation",
    "body_mode",
);
const ASSEMBLE: Task = Task(
    "wtn-zyme#delivery_octets.bounded_body_assembly",
    "body_assemble",
);
const DENIALS: Task = Task(
    "wtn-zyme#delivery_octets.denied_body_diagnostics",
    "body_denials",
);
const CLAIMS: Task = Task("wtn-zyme#delivery_octets.claim_body_join", "body_claims");

fn negotiation(cases: &mut Vec<Probe>) {
    for protocol in MCP {
        for method in METHODS {
            MODE.add(
                cases,
                json!([[protocol, true], method, "body"]),
                plan(protocol, method),
            );
            MODE.add(
                cases,
                json!([[protocol, false], method, "body"]),
                json!({"hold":"original_required"}),
            );
        }
        MODE.add(
            cases,
            json!([[protocol, true], "read", "claim_body"]),
            json!({"hold":"claim_required"}),
        );
    }
}

fn assemble(cases: &mut Vec<Probe>) {
    let source = json!(["a".repeat(64), "order", 100]);
    for size in [4095, 4096, 4097] {
        let args = json!([source, size, [[0, "ff".repeat(size - 1)], [size - 1, "00"]]]);
        let want = if size == 4097 {
            json!({"hold":"length"})
        } else {
            let mut raw = vec![255; size - 1];
            raw.push(0);
            json!([source, size + 100, [raw, size, false], sha(&raw)])
        };
        ASSEMBLE.add(cases, args, want);
    }
    ASSEMBLE.add(
        cases,
        json!([source, 2, [[0, "ff"]]]),
        json!({"hold":"length"}),
    );
}

fn denials(cases: &mut Vec<Probe>) {
    let raw = b"\xffmarker42";
    let h = identity(raw);
    let withheld = json!({"withheld":"not_paid","bytes":h[0],"sha256":h[1]});
    let refusal = json!({
        "refusal":"not_paid","bytes":h[0],"sha256":h[1],
        "message":hex::encode(raw),"rules":"marker42"
    });
    let expected = json!([["a", h], ["b", identity(b"marker42")]]);
    let denied = json!([["b", refusal], ["a", withheld]]);
    DENIALS.add(
        cases,
        json!([expected, denied]),
        json!({"reasons":["missing_scope","mismatch"],"requests":[]}),
    );
}

fn claims(cases: &mut Vec<Probe>) {
    let [a, b, c] = ["a", "b", "c"].map(|id| json!(["b".repeat(64), id, 100]));
    let h = identity(&[255]);
    let ok = json!([a, "equal", h]);
    let bin = original(&[255]);
    let hidden = json!(["original",{"withheld":"not_paid","bytes":1,"sha256":h[1]}]);
    for include in [true, false] {
        let mut rows = [
            json!([a, "given", h, true]),
            json!([b, "paid", h, true]),
            json!([c, "paid", h, false]),
        ];
        if include {
            for (row, reply) in rows.iter_mut().zip([&bin, &bin, &hidden]) {
                row.as_array_mut().unwrap().push(reply.clone());
            }
        }
        let mut reusable = vec![json!(["a", "given", h])];
        let mut unresolved = vec!["c"];
        if include {
            reusable.push(json!(["b", "paid", h]));
        } else {
            unresolved.insert(0, "b");
        }
        for _ in 0..2 {
            let want = json!({"reusable":reusable,"unresolved":unresolved});
            CLAIMS.add(cases, json!([[ok], include, rows]), want);
            rows.reverse();
            reusable.reverse();
            unresolved.reverse();
        }
    }
    for replacement in [hidden, Value::Null, original(b"ff")] {
        let claim = json!([a, "paid", h, true, replacement]);
        CLAIMS.add(
            cases,
            json!([[ok], true, [claim]]),
            json!({"reusable":[],"unresolved":["a"]}),
        );
    }
}

pub(super) fn add(cases: &mut Vec<Probe>) {
    negotiation(cases);
    assemble(cases);
    denials(cases);
    claims(cases);
}
