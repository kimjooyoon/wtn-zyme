use super::{Probe, Task, Value, json, sha};

const SUBJECT: Task = Task(
    "wtn-zyme#evidence_recheck.evidence_subject_lookup",
    "proof_subject",
);
const SHORTCUT: Task = Task(
    "wtn-zyme#evidence_recheck.exact_proof_shortcut",
    "proof_shortcut",
);
const GATE: Task = Task(
    "wtn-zyme#evidence_recheck.predicate_authority_gate",
    "proof_gate",
);
const MEMO: Task = Task(
    "wtn-zyme#evidence_recheck.evidence_scope_memo",
    "proof_memo",
);
const FETCH: Task = Task(
    "wtn-zyme#evidence_recheck.evidence_fetch_batch",
    "proof_fetch",
);
const BYTES: Task = Task(
    "wtn-zyme#evidence_recheck.byte_budget_partition",
    "proof_bytes",
);
const DIGEST: Task = Task(
    "wtn-zyme#evidence_recheck.raw_digest_comparison",
    "proof_digest",
);
const TEXT: Task = Task(
    "wtn-zyme#evidence_recheck.text_rule_admission",
    "proof_text",
);
const WORK: Task = Task("wtn-zyme#evidence_recheck.rule_work_estimate", "proof_work");
const RESUME: Task = Task(
    "wtn-zyme#evidence_recheck.pending_evidence_resume",
    "proof_resume",
);

fn base(raw: &[u8], claims: Value) -> Value {
    let d = sha(raw);
    json!([
        [1, 2, 3, 4, 5],
        [[1, d, raw.len(), 0]],
        [
            [1, format!("sha256-{d}"), 5, "tested", null],
            [2, format!("check-{}", sha(b"has x")), 5, "tested", "has x"],
            [
                3,
                format!("check-{}", sha(b"lacks x")),
                5,
                "tested",
                "lacks x"
            ],
            [4, format!("sha256-{}", sha(b"ff")), 5, "tested", null],
            [5, format!("check-{}", sha(b"\0asm")), 5, "tested", null]
        ],
        claims
    ])
}

fn access(rev: u32, grants: Value) -> Value {
    let at = [1, 2, 3, rev];
    json!([at, at, at, grants])
}

fn extend(mut args: Value, fields: impl IntoIterator<Item = Value>) -> Value {
    args.as_array_mut().unwrap().extend(fields);
    args
}

fn memo(raw: &[u8], origin: u32, revision: u32, predicate: &[u8]) -> String {
    let terms = json!(["text", format!("check-{}", sha(predicate)), 5, "tested"]);
    let tuple = json!([
        "zyme.evidence.v1",
        [1, 2, 3, revision, 5],
        origin,
        1,
        sha(raw),
        raw.len(),
        terms
    ]);
    sha(tuple.to_string().as_bytes())
}

fn ticket(raw: &[u8], order: u32, origin: u32) -> Value {
    let key = memo(raw, origin, 4, b"has x");
    let binding = json!(["zyme.pending.v1", key, order, null, 2]);
    json!([order, 2, sha(binding.to_string().as_bytes())])
}

fn subjects(cases: &mut Vec<Probe>) {
    let args = base(
        b"x",
        json!([
            [11, 1, 9001, 1, [1, 1], 1],
            [11, 1, 9001, 1, [1, 1], 1],
            [12, 1, null, 1, [1, 1], 1],
            [13, 0, 9001, 1, [1, 1], 1],
            [14, 1, 9001, 1, [2, 1], 1],
            [15, 1, 9001, 1, [1, 4], 4]
        ]),
    );
    SUBJECT.add(
        cases,
        args.clone(),
        json!([
            [11, "subject", 1],
            [11, "subject", 1],
            [12, "pending", "no_origin"],
            [13, "pending", "unpaid"],
            [14, "pending", "proof_version"],
            [15, "pending", "proof_body"]
        ]),
    );
    SHORTCUT.add(
        cases,
        args.clone(),
        json!([[[11, 1], [11, 1]], [[12, 1], [13, 1], [14, 1], [15, 4]], 0]),
    );
    FETCH.add(
        cases,
        extend(args, [access(4, json!([])), json!([]), json!(0)]),
        json!([[], []]),
    );
}

fn scope(cases: &mut Vec<Probe>) {
    let mut args = base(
        b"x",
        json!([
            [11, 1, 9001, 1, [1, 1], 2],
            [12, 1, 9001, 1, null, 2],
            [13, 1, 9001, 1, null, 3],
            [14, 1, 9001, 1, null, 2]
        ]),
    );
    let grants = json!([[11, 1, 1, 1], [12, 1, 0, 1], [13, 1, 1, 1], [14, 1, 1, 1]]);
    let hit = memo(b"x", 9001, 4, b"has x");
    let other = memo(b"x", 9001, 4, b"lacks x");
    let gate = extend(args.clone(), [access(4, grants.clone())]);
    GATE.add(
        cases,
        gate.clone(),
        json!([
            [11, 2, "recheck", hit],
            [12, 2, "pending", null],
            [13, 3, "recheck", other],
            [14, 2, "recheck", hit]
        ]),
    );
    for (policy, label) in [("tested", "matched"), ("failed", "mismatch")] {
        MEMO.add(
            cases,
            extend(gate.clone(), [json!([[hit, 1, policy]])]),
            json!([
                [11, 2, label, null],
                [12, 2, "pending", null],
                [13, 3, "recheck", other],
                [14, 2, label, null]
            ]),
        );
    }
    args[0][3] = json!(5);
    let fresh = memo(b"x", 9001, 5, b"has x");
    MEMO.add(
        cases,
        extend(args, [access(5, grants), json!([[hit, 1, "tested"]])]),
        json!([
            [11, 2, "recheck", fresh],
            [12, 2, "pending", null],
            [13, 3, "recheck", memo(b"x", 9001, 5, b"lacks x")],
            [14, 2, "recheck", fresh]
        ]),
    );
}

fn fetch_limit(cases: &mut Vec<Probe>) {
    let mut claims = Vec::new();
    let mut grants = Vec::new();
    for id in 1..=4097 {
        claims.push(json!([id, 1, 20000 + id, 1, null, 2]));
        grants.push([id, 1, 1, 1]);
        if id % 128 == 0 {
            claims.push(json!([5000 + id, 1, 9001, 1, null, 2]));
            grants.push([5000 + id, 1, 1, 1]);
        }
    }
    claims.push(json!([9999, 1, 20001, 1, null, 3]));
    grants.push([9999, 1, 1, 1]);
    let args = extend(
        base(b"x", Value::Array(claims)),
        [
            access(4, json!(grants)),
            json!([[memo(b"x", 9001, 4, b"has x"), 1, "tested"]]),
            json!(4097),
        ],
    );
    let mut groups = vec![json!([1, [0, 4129]])];
    for slot in 1..4096 {
        groups.push(json!([slot + 1, [slot + slot / 128]]));
    }
    FETCH.add(cases, args, json!([groups, [ticket(b"x", 4097, 24097)]]));
}

fn raw_bodies(cases: &mut Vec<Probe>) {
    let grant = access(4, json!([[11, 1, 1, 1]]));
    let raw = base(
        b"\xff",
        json!([
            [11, 1, 9001, 1, null, 1],
            [11, 1, 9001, 1, null, 4],
            [11, 1, 9001, 1, null, 2]
        ]),
    );
    let fetch = extend(raw, [grant.clone(), json!([]), json!([1, 1])]);
    let read = extend(fetch.clone(), [json!([[11, "ff"]])]);
    DIGEST.add(
        cases,
        read.clone(),
        json!([[11, 1, "matched"], [11, 4, "mismatch"], [11, 2, "pending"]]),
    );
    DIGEST.add(
        cases,
        extend(fetch, [json!([[11, "6666"]])]),
        json!([[11, 1, "pending"], [11, 4, "pending"], [11, 2, "pending"]]),
    );
    TEXT.add(
        cases,
        read,
        json!([
            [11, 1, "pending", 0],
            [11, 4, "pending", 0],
            [11, 2, "pending", 0]
        ]),
    );
    let valid = base(
        "x\u{fffd}".as_bytes(),
        json!([[11, 1, 9001, 1, null, 2], [11, 1, 9001, 1, null, 5]]),
    );
    let args = extend(
        valid,
        [grant, json!([]), json!([1, 4]), json!([[11, "78efbfbd"]])],
    );
    TEXT.add(
        cases,
        args,
        json!([[11, 2, "admitted", 1], [11, 5, "pending", 0]]),
    );
}

fn budgets(cases: &mut Vec<Probe>) {
    let claims = json!([
        [11, 1, 9, 1, null, 2],
        [12, 1, 10, 1, null, 2],
        [13, 1, 9, 1, null, 2]
    ]);
    let grants = access(4, json!([[11, 1, 1, 1], [12, 1, 1, 1], [13, 1, 1, 1]]));
    let args = extend(base(b"xx", claims), [grants, json!([])]);
    let tickets = json!([
        ticket(b"xx", 11, 9),
        ticket(b"xx", 12, 10),
        ticket(b"xx", 13, 9)
    ]);
    BYTES.add(
        cases,
        extend(args.clone(), [json!([2, 3])]),
        json!([[[11, [0, 2]]], [tickets[1]], 2, 4]),
    );
    let full = extend(args, [json!([2, 4])]);
    BYTES.add(
        cases,
        full.clone(),
        json!([[[11, [0, 2]], [12, [1]]], [], 4, null]),
    );
    let read = extend(full, [json!([[11, "7878"], [12, "7878"]])]);
    let pending = json!([
        [11, 2, "pending", 0],
        [12, 2, "pending", 0],
        [13, 2, "pending", 0]
    ]);
    WORK.add(
        cases,
        extend(read.clone(), [json!([2, 3])]),
        json!([pending, 2, 3, tickets]),
    );
    let refill = extend(read, [json!([2, 6])]);
    let matched = json!([
        [11, 2, "matched", 2],
        [12, 2, "matched", 2],
        [13, 2, "matched", 0]
    ]);
    WORK.add(cases, refill.clone(), json!([matched, 6, 0, []]));
    let mut resume = extend(refill, [tickets]);
    RESUME.add(cases, resume.clone(), json!([matched, 6, 0, []]));
    resume[4][3][1][2] = json!(0);
    resume[3][2][4] = json!([1, 2]);
    resume[7] = json!([[11, "7878"]]);
    RESUME.add(
        cases,
        resume,
        json!([
            [
                [11, 2, "matched", 2],
                [12, 2, "pending", 0],
                [13, 2, "pending", 0]
            ],
            4,
            0,
            []
        ]),
    );
}

pub(super) fn add(cases: &mut Vec<Probe>) {
    subjects(cases);
    scope(cases);
    fetch_limit(cases);
    raw_bodies(cases);
    budgets(cases);
}
