use super::*;

fn more(base: &Value, extra: &[Value]) -> Value {
    let mut args = base.as_array().expect("proof_tuple").clone();
    args.extend_from_slice(extra);
    Value::Array(args)
}

fn ticket(order: usize, key: &str, rule: usize) -> Value {
    let claim = json!(["zyme.pending.v1", key, order, null, rule]);
    json!([order, rule, hash(claim.to_string().as_bytes())])
}

pub(super) fn add(jobs: &mut Vec<Value>, p: &Page) -> Result<()> {
    let [market, sid, actor, rev] = p.at;
    let pin = [market, sid, actor, rev, 5];
    let a = p.origins[0];
    let c = p.origins[1];
    let open = p.origins[2];
    let x = hash(b"x");
    let bin = hash(&[255]);
    let proof = format!("sha256-{x}");
    let pass = format!("check-{}", hash(b"has x"));
    let fail = format!("check-{}", hash(b"lacks x"));
    let terms = json!([
        [1, proof, 5, "tested", null],
        [2, pass, 5, "tested", "has x"],
        [3, fail, 5, "tested", "lacks x"]
    ]);
    let versions = json!([[1, x, 1, 0], [2, bin, 1, 0]]);
    let paid = |i: usize| usize::from(p.slots[i][1].is_number());
    let bits = |i: usize| usize::from(p.slots[i][2].is_number());
    let visible = bits(0) == 1;
    check(
        (bits(2) == 1) == visible && (p.checks[2][0][3] == true) == visible,
        "positions_check_scope",
    )?;
    let base = |orders: Value| json!([pin, versions, terms, orders]);
    let access = json!([
        p.at,
        p.at,
        p.at,
        [
            [1, 1, 1, bits(0)],
            [2, 1, 1, bits(1)],
            [3, 1, 1, bits(2)],
            [4, 1, 1, bits(3)]
        ]
    ]);
    let facts = base(json!([
        [1, paid(0), a, 1, [1, 1], 1],
        [2, paid(1), a, 1, [1, 1], 1],
        [3, paid(2), c, 2, null, 1],
        [4, paid(3), open, 1, null, 2]
    ]));
    push(
        jobs,
        "proof_subject",
        facts.clone(),
        json!([
            [1, "subject", 1],
            [2, "subject", 1],
            [3, "subject", 2],
            [4, "pending", "unpaid"]
        ]),
    );
    push(
        jobs,
        "proof_shortcut",
        facts.clone(),
        json!([[[1, 1], [2, 1]], [[3, 1], [4, 2]], 0]),
    );
    let key = |origin: usize, v: usize, label: &str| {
        hash(
            json!([
                "zyme.evidence.v1",
                pin,
                origin,
                v,
                versions[v - 1][1],
                1,
                ["text", label, 5, "tested"]
            ])
            .to_string()
            .as_bytes(),
        )
    };
    let (ka, kc, kf) = (key(a, 1, &pass), key(c, 2, &pass), key(a, 1, &fail));
    let (ta, tc, tf) = (ticket(1, &ka, 2), ticket(3, &kc, 2), ticket(1, &kf, 3));
    let claims = base(json!([
        [1, paid(0), a, 1, null, 2],
        [3, paid(2), c, 2, null, 2],
        [1, paid(0), a, 1, null, 3],
        [2, paid(1), a, 1, [1, 1], 1],
        [4, paid(3), open, 1, null, 2]
    ]));
    let body = if visible {
        json!([[1, "78"], [3, "ff"]])
    } else {
        json!([])
    };
    let args = more(&claims, std::slice::from_ref(&access));
    let state = |order: usize, rule: usize, k: &str| {
        if visible {
            json!([order, rule, "recheck", k])
        } else {
            json!([order, rule, "pending", null])
        }
    };
    let want = json!([
        state(1, 2, &ka),
        state(3, 2, &kc),
        state(1, 3, &kf),
        [2, 1, "paid", null],
        [4, 2, "pending", null]
    ]);
    push(jobs, "proof_gate", args.clone(), want.clone());
    let mut cached = want.clone();
    if visible {
        cached[0] = json!([1, 2, "matched", null]);
        cached[2] = json!([1, 3, "mismatch", null]);
    }
    push(
        jobs,
        "proof_memo",
        more(
            &args,
            &[json!([
                [ka, 1, "tested"],
                [kf, 1, "failed"],
                [kc, 0, "unverified"]
            ])],
        ),
        cached,
    );
    let task = more(&args, &[json!([])]);
    let first = if visible {
        json!([[1, [0, 2]]])
    } else {
        json!([])
    };
    let delayed = if visible { json!([tc]) } else { json!([]) };
    push(
        jobs,
        "proof_fetch",
        more(&task, &[json!(1)]),
        json!([first, delayed]),
    );
    push(
        jobs,
        "proof_bytes",
        more(&task, &[json!([2, 1])]),
        json!([first, delayed, bits(0), visible.then_some(2)]),
    );
    let tickets = json!([ta, tc, tf]);
    push(
        jobs,
        "proof_bytes",
        more(&task, &[json!([2, 0])]),
        json!([
            [],
            if visible { tickets.clone() } else { json!([]) },
            0,
            visible.then_some(1)
        ]),
    );
    let digests = more(
        &facts,
        &[
            access,
            json!([]),
            json!([1, 1]),
            if visible {
                json!([[3, "ff"]])
            } else {
                json!([])
            },
        ],
    );
    push(
        jobs,
        "proof_digest",
        digests,
        json!([
            [1, 1, "paid"],
            [2, 1, "paid"],
            [3, 1, if visible { "mismatch" } else { "pending" }],
            [4, 2, "pending"]
        ]),
    );
    let ready = more(&task, &[json!([2, 2]), body]);
    let admit = if visible { "admitted" } else { "pending" };
    push(
        jobs,
        "proof_text",
        ready.clone(),
        json!([
            [1, 2, admit, bits(0)],
            [3, 2, "pending", 0],
            [1, 3, admit, bits(0)],
            [2, 1, "pending", 0],
            [4, 2, "pending", 0]
        ]),
    );
    let label = |k: usize| match p.checks[2][k][3].as_bool() {
        Some(true) => "matched",
        Some(false) => "mismatch",
        None => "pending",
    };
    let work = more(&ready, &[json!([0, 2])]);
    let mut expected = json!([
        [1, 2, label(0), bits(0)],
        [3, 2, label(2), 0],
        [1, 3, label(1), bits(0)],
        [2, 1, "paid", 0],
        [4, 2, "pending", 0]
    ]);
    push(
        jobs,
        "proof_work",
        work.clone(),
        json!([expected, 2 * bits(0), 0, delayed]),
    );
    expected[3][2] = "pending".into();
    push(
        jobs,
        "proof_resume",
        more(&work, &[tickets]),
        json!([expected, 2 * bits(0), 0, delayed]),
    );
    Ok(())
}
