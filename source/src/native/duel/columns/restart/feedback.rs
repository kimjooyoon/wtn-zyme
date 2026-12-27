use super::{Reopened, Result, Value, check, digest, json, push, reject};
use wtn_zyme::{Agent, book::Book, flow::Flow};

fn restore(data: &Reopened) -> Result<Value> {
    let spec: Value = serde_json::from_str(include_str!("../../../../../../streams/2.json"))?;
    let mut a = Agent::open(None).map_err(|_| "restart_agent")?;
    let image = a
        .request(&json!([39, spec]))
        .map_err(|_| "restart_compile")?;
    drop(a);
    let rows = json!([[1, 40], [1, 0], [1, 54], [65536, 7]]);
    let mut changed = image[2].clone();
    changed[3] = json!(255);
    check(Flow::restore(&image[1], &changed).is_err(), "restart_stale")?;
    let run = |f: Flow| -> Result<Value> {
        let mut book = Book::<8>::default();
        let mut receipts = vec![];
        let r = f
            .drive(&rows, |e| {
                let ack = book.apply(e)?;
                receipts.push((e, ack));
                Ok(ack)
            })
            .map_err(|_| "restart_feedback")?;
        check(
            r.consumed == 4
                && r.emitted == 3
                && r.state == [2]
                && receipts[0].0 == [2, 1, 0, 40]
                && receipts[1].0 == [2, 1, 0, 60]
                && receipts[2].0 == [2, 65536, 0, 22]
                && receipts[0].1[0] == 1
                && receipts[1].1[0] == 1
                && receipts[2].1[0] == 0
                && format!("deposit buyer {}\n", receipts[1].1[2]).as_bytes()
                    == &data.image[..data.prefix],
            "restart_feedback_roll_back",
        )?;
        Ok(json!([r.state, r.last, receipts]))
    };
    let direct = run(Flow::compile(&spec).map_err(|_| "restart_direct")?)?;
    let restored = run(Flow::restore(&image[1], &image[2]).map_err(|_| "restart_image")?)?;
    check(restored == direct, "restart_restored_state")?;
    Ok(json!([image[1], digest(&rows)?, digest(&direct)?]))
}

fn envelope_len(want: &Value) -> Result<usize> {
    Ok(serde_json::to_vec(&json!({"authority":"none","dispatch":false,"preview":want}))?.len())
}

pub(super) fn append(jobs: &mut Vec<Value>, data: &Reopened) -> Result<Value> {
    let program = restore(data)?;
    let source = &data.source;
    let host = &source["revision"][0];
    let subject = &source["revision"][1];
    let artifact = &source["reopen"][0];
    let policy = &source["receipt_query"];
    let flow = &program[0];
    let a = &program[1];
    let b = &program[2];
    let prior = json!([["read", 1], ["read", 2], ["write", 3]]);
    let live = json!([["read", 1], ["read", 3], ["write", 2]]);
    let graph = json!([
        "reconcile",
        3,
        [
            ["read", []],
            ["effect", [0]],
            ["read", [1]],
            ["pure", [0, 2]]
        ]
    ]);
    let trace = [
        (0, "verified"),
        (1, "issued"),
        (1, "committed"),
        (1, "verified"),
        (2, "verified"),
        (3, "verified"),
    ];
    let bindings = json!([["feedback", b], ["program", flow]]);
    let base = json!([graph, subject, bindings]);
    let links = json!({"feedback":b,"program":flow});
    let intent = digest(&json!(["zyme.resume", 1, graph, subject, links]))?;
    let saved = json!([intent, host, policy, artifact, 20]);
    let now = json!([intent, host, policy, artifact, 19]);
    for (i, (state, id, parents)) in [
        ("next", 0, vec![]),
        ("hold", 1, vec![]),
        ("hold", 1, vec![]),
        ("verify", 1, vec![]),
        ("next", 2, vec![1]),
        ("next", 3, vec![0, 2]),
        ("done", 3, vec![]),
    ]
    .into_iter()
    .enumerate()
    {
        let prefix = &trace[..i];
        push(
            jobs,
            "resume_cut",
            json!([graph, prefix]),
            json!([state, id]),
        );
        let need = json!([state, id, parents]);
        let size = envelope_len(&need)?;
        push(jobs, "resume_need", json!([graph, prefix, size]), need);
        reject(jobs, "resume_need", json!([graph, prefix, size - 1]));
        for (owner, epoch, t) in [("x", 1, 20), ("y", 2, 19), ("y", 2, 20), ("y", 2, 21)] {
            let expected = if t == 20 && owner == "y" {
                json!([state, id])
            } else {
                json!(["fenced", null])
            };
            push(
                jobs,
                "resume_transfer",
                json!([
                    base,
                    [intent, "x", 1, 20],
                    [intent, "y", 2, 20, 21],
                    [owner, epoch, t],
                    [intent, 2, prefix]
                ]),
                expected,
            );
        }
    }
    reject(
        jobs,
        "resume_cut",
        json!([graph, [[0, "verified"], [1, "verified"]]]),
    );
    reject(
        jobs,
        "resume_cut",
        json!([graph, [[0, "verified"], [1, "issued"], [1, "issued"]]]),
    );
    for token in [subject, host] {
        let fingerprint = digest(&json!(["zyme.resume", 1, graph, token, links]))?;
        for binds in [bindings.clone(), json!([bindings[1], bindings[0]])] {
            push(
                jobs,
                "resume_intent",
                json!([graph, token, binds]),
                json!(fingerprint),
            );
        }
    }
    let items = json!([
        [1, "share", artifact],
        [2, "secret", subject],
        [3, "share", flow]
    ]);
    for (i, why) in ["intent", "host", "policy", "artifact", "expired", "valid"]
        .into_iter()
        .enumerate()
    {
        let mut n = now.clone();
        if i < 4 {
            n[i] = a.clone();
        } else if i == 4 {
            n[4] = json!(20);
        }
        let current = why == "valid";
        push(jobs, "resume_fresh", json!([saved, n]), json!(why));
        push(
            jobs,
            "resume_reads",
            json!([saved, n, prior, live]),
            json!([why, if current { json!([1]) } else { json!([]) }]),
        );
        push(
            jobs,
            "resume_handoff",
            json!([saved, n, prior, live, items]),
            json!([
                why,
                if current {
                    json!([[1, artifact]])
                } else {
                    json!([])
                }
            ]),
        );
        let edits = json!([
            [0, a, b, []],
            [1, host, subject, [[0, a]]],
            [2, host, subject, [[1, host]]],
            [3, host, subject, []]
        ]);
        let nodes = json!([[b, []], [host, [0]], [host, [1]], [host, []]]);
        let output = if current {
            json!(["valid", [3], [1, 2]])
        } else {
            json!([why, [], [0, 1, 2, 3]])
        };
        push(
            jobs,
            "resume_rebase",
            json!([saved, n, nodes, edits]),
            output,
        );
    }
    let actions = json!([
        intent,
        [[subject, "effect", 0], [policy, "read", 1], [a, "read", 2]]
    ]);
    for (history, grants, branch, stop) in [
        (
            json!([[subject, "uncertain"]]),
            json!([1]),
            json!(["hold", subject]),
            json!(["hold", subject]),
        ),
        (
            json!([[policy, "failed"]]),
            json!([1]),
            json!(["stop", null]),
            json!(["need_read", 2]),
        ),
        (
            json!([[policy, "failed"], [policy, "failed"]]),
            json!([1, 2]),
            json!(["next", a]),
            json!(["available", a]),
        ),
        (
            json!([[policy, "failed"], [a, "unsupported"]]),
            json!([1, 2]),
            json!(["stop", null]),
            json!(["exhausted", null]),
        ),
    ] {
        let args = json!([actions, [intent, history], grants]);
        push(jobs, "resume_branch", args.clone(), branch);
        push(jobs, "resume_stop", args, stop);
    }
    Ok(
        json!({"flow":program,"intent":intent,"trace":digest(&json!(trace))?,"prefixes":trace.len()+1,"stale":1}),
    )
}
