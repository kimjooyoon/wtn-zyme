fn token(c: char) -> String {
    c.to_string().repeat(64)
}

fn context() -> (Value, Value) {
    let saved = json!([token('1'), token('2'), token('3'), token('4'), 50]);
    let mut live = saved.clone();
    live[4] = json!(49);
    (saved, live)
}

fn alternatives() -> Value {
    json!([
        [
            token('a'),
            [
                [token('1'), "read", 3],
                [token('2'), "pure", 0],
                [token('3'), "read", 5],
                [token('4'), "effect", 0]
            ]
        ],
        [token('a'), []],
        [3]
    ])
}

#[test]
fn repeated_denials_exhaust_each_candidate_once_and_require_only_a_missing_read() {
    let mut args = alternatives();
    for k in ['1', '2'] {
        let next = preview("resume_branch", args.clone());
        assert_eq!(next, json!(["next", token(k)]));
        assert_eq!(
            preview("resume_stop", args.clone()),
            json!(["available", token(k)])
        );
        for _ in 0..2 {
            args[1][1]
                .as_array_mut()
                .unwrap()
                .push(json!([next[1], "failed"]));
        }
    }
    assert_eq!(
        preview("resume_branch", args.clone()),
        json!(["stop", null])
    );
    assert_eq!(
        preview("resume_stop", args.clone()),
        json!(["need_read", 5])
    );
    args[2] = json!([3, 5]);
    assert_eq!(
        preview("resume_branch", args.clone()),
        json!(["next", token('3')])
    );
    args[1][1]
        .as_array_mut()
        .unwrap()
        .push(json!([token('3'), "unsupported"]));
    args[2] = json!([]);
    assert_eq!(preview("resume_stop", args), json!(["exhausted", null]));
}

#[test]
fn unresolved_effect_blocks_other_choices_and_denials_cannot_cross_intents() {
    let mut v = alternatives();
    v[1][1] = json!([[token('4'), "uncertain"], [token('4'), "failed"]]);
    for name in ["resume_branch", "resume_stop"] {
        assert_eq!(preview(name, v.clone()), json!(["hold", token('4')]));
        for (ptr, bad) in [
            ("/1/0", json!(token('b'))),
            ("/1/1/0/0", json!(token('f'))),
            ("/1/1/0/0", json!(token('2'))),
            ("/1/1/0/1", json!("retry")),
            ("/0/1/1/0", json!(token('1'))),
            ("/0/1/2/2", json!(0)),
            ("/2", json!([3, 3])),
        ] {
            let mut args = v.clone();
            *args.pointer_mut(ptr).unwrap() = bad;
            assert_eq!(answer(name, args)["fault"], "shape");
        }
    }
}

fn lease() -> Value {
    let base = json!([graph(), token('5'), [["port", token('6')]]]);
    let intent = preview("resume_intent", base.clone());
    json!([
        base,
        [intent, "old", 7, 20],
        [intent, "new", 8, 20, 30],
        ["new", 8, 20],
        [intent, 8, [[0, "verified"]]]
    ])
}

#[test]
fn only_the_fenced_successor_may_continue_after_expiry_without_repeating_a_completed_task() {
    let mut args = lease();
    for (trace, state, i) in [
        (json!([]), "next", 0),
        (json!([[0, "verified"], [1, "issued"]]), "hold", 1),
        (
            json!([[0, "verified"], [1, "issued"], [1, "committed"]]),
            "verify",
            1,
        ),
        (
            json!([
                [0, "verified"],
                [1, "issued"],
                [1, "committed"],
                [1, "verified"]
            ]),
            "next",
            2,
        ),
        (
            json!([
                [0, "verified"],
                [1, "issued"],
                [1, "committed"],
                [1, "verified"],
                [2, "verified"],
                [4, "verified"]
            ]),
            "done",
            4,
        ),
    ] {
        args[4][2] = trace;
        assert_eq!(preview("resume_transfer", args.clone()), json!([state, i]));
    }
    for (ptr, bad) in [
        ("/3/0", json!("old")),
        ("/3/1", json!(7)),
        ("/3/2", json!(19)),
        ("/3/2", json!(30)),
        ("/4/1", json!(7)),
        ("/4/0", json!(token('1'))),
        ("/2/3", json!(19)),
        ("/1/2", json!(u64::MAX)),
        ("/2/0", json!(token('3'))),
        ("/0/1", json!(token('2'))),
    ] {
        let mut stale = args.clone();
        *stale.pointer_mut(ptr).unwrap() = bad;
        assert_eq!(preview("resume_transfer", stale), json!(["fenced", null]));
    }
    args[4][2] = json!([[1, "issued"]]);
    assert_eq!(answer("resume_transfer", args)["fault"], "shape");
}

fn edits() -> Value {
    let (saved, live) = context();
    let (a, b, c, d) = (token('a'), token('b'), token('c'), token('d'));
    json!([
        saved,
        live,
        [[a, []], [a, [0]], [a, [1]], [a, []]],
        [
            [0, a, b, []],
            [1, a, c, [[0, b]]],
            [2, a, d, [[1, c]]],
            [3, a, b, []]
        ]
    ])
}

#[test]
fn interrupted_edits_skip_applied_nodes_and_isolate_changed_preconditions() {
    let mut args = edits();
    assert_eq!(
        preview("resume_rebase", args.clone()),
        json!(["valid", [0, 1, 2, 3], []])
    );
    args[2][0][0] = json!(token('b'));
    assert_eq!(
        preview("resume_rebase", args.clone()),
        json!(["valid", [1, 2, 3], []])
    );
    args[2][1][1] = json!([]);
    assert_eq!(
        preview("resume_rebase", args.clone()),
        json!(["valid", [3], [1, 2]])
    );
    args[2][0][0] = json!(token('d'));
    assert_eq!(
        preview("resume_rebase", args.clone()),
        json!(["valid", [3], [0, 1, 2]])
    );
    args[1][4] = json!(50);
    assert_eq!(
        preview("resume_rebase", args),
        json!(["expired", [], [0, 1, 2, 3]])
    );
}

#[test]
fn duplicate_reordered_or_cyclic_patch_inputs_fail_closed() {
    for (ptr, bad) in [
        ("/3/1/0", json!(0)),
        ("/2/2/1", json!([2])),
        ("/3/0/3", json!([[0, token('b')]])),
        ("/3/1/3", json!([[0, token('b')], [0, token('b')]])),
        ("/3/2/1", json!("short")),
        ("/2", json!(vec![json!([token('b'), []]); 257])),
    ] {
        let mut v = edits();
        *v.pointer_mut(ptr).unwrap() = bad;
        assert_eq!(answer("resume_rebase", v)["fault"], "shape");
    }
}

#[test]
fn independent_recipient_gets_only_explicitly_shareable_common_read_inputs() {
    let (saved, live) = context();
    let mut v = json!([
        saved,
        live,
        [["read", 1], ["read", 2], ["read", 3], ["write", 4]],
        [["read", 1], ["read", 2], ["read", 4], ["read", 5]],
        [
            [1, "share", token('a')],
            [2, "secret", token('b')],
            [3, "share", token('c')],
            [4, "share", token('d')],
            [5, "share", token('e')]
        ]
    ]);
    let capsule = preview("resume_handoff", v.clone());
    assert_eq!(capsule, json!(["valid", [[1, token('a')]]]));
    let actual = preview(
        "resume_intent",
        json!([graph(), token('5'), [["input", capsule[1][0][1]]]]),
    );
    let expected = preview(
        "resume_intent",
        json!([graph(), token('5'), [["input", token('a')]]]),
    );
    assert_eq!(actual, expected);
    for (ptr, bad) in [
        ("/4/1/0", json!(1)),
        ("/4/2/1", json!("raw")),
        ("/4/3/2", json!("payload")),
        (
            "/4",
            json!(
                (1..=33)
                    .map(|i| json!([i, "share", token('d')]))
                    .collect::<Vec<_>>()
            ),
        ),
    ] {
        let mut input = v.clone();
        *input.pointer_mut(ptr).unwrap() = bad;
        assert_eq!(answer("resume_handoff", input)["fault"], "shape");
    }
    v[1][2] = json!(token('d'));
    assert_eq!(preview("resume_handoff", v), json!(["policy", []]));
}
