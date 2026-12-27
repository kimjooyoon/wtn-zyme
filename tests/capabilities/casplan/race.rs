#[test]
fn replay_binds_every_intent_field_including_the_original_failure() {
    let image = state()[0].clone();
    let op = json!([1, 8, [1, 1], 7, 2]);
    let stale = json!([2, 9, [1, 1], 7, 3]);
    let next = json!([3, 10, [1, 1], 8, 4]);
    let mut calls = vec![op.clone(), stale.clone(), next, op.clone(), stale];
    for i in 1..5 {
        let mut collision = op.clone();
        collision[i] = if i == 2 { json!([2, 1]) } else { json!(33) };
        calls.push(collision);
    }
    let result = run("cas_once", json!([image, calls]));
    assert_eq!(result[0], json!([[1, 1], 9, 4]));
    assert_eq!(result[2], json!([1, 3]));
    let replies = &result[1];
    assert_eq!(replies[0], replies[3]);
    assert_eq!(replies[1], replies[4]);
    assert_eq!(replies[1], json!([2, "stale", 8]));
    assert!(
        replies.as_array().unwrap()[5..]
            .iter()
            .all(|r| r == &json!([1, "conflict", null]))
    );
    bad("cas_once", json!([image, [[2, 8, [1, 2], 7, 4]]]));
}

#[test]
fn revoked_tokens_and_late_publications_cannot_commit_again() {
    let image = state()[0].clone();
    let a = json!(["reserve", 1, 4, [[1, 1], 7, 4]]);
    let b = json!(["reserve", 2, 5, [[1, 1], 7, 5]]);
    let cancel = json!(["cancel", 1, 4]);
    let old = json!(["publish", 1, 4]);
    let new = json!(["publish", 2, 5]);
    for slot in 2..=4 {
        let mut events = vec![
            a.clone(),
            cancel.clone(),
            b.clone(),
            new.clone(),
            new.clone(),
            json!(["cancel", 2, 5]),
        ];
        events.insert(slot, old.clone());
        let result = run("cas_withdraw", json!([image, events]));
        assert_eq!(result[0], json!([[1, 1], 8, 5]));
        assert_eq!(result[1], 5);
        assert_eq!(result[2][slot], json!([1, "withdrawn"]));
        assert_eq!(result[2][6], json!([2, "published"]));
    }
    for events in [
        json!([a, b]),
        json!([a, cancel, a]),
        json!([a, old, b]),
        json!([a, ["publish", 1, 5]]),
        json!([a, new]),
        json!([["reserve", 1, 4, [[2, 1], 7, 5]]]),
    ] {
        bad("cas_withdraw", json!([image, events]));
    }
}

#[test]
fn distinct_interleavings_keep_one_winner_and_a_minimal_divergence() {
    let mut agent = fresh();
    let mut seen = std::collections::BTreeSet::new();
    for seed in 0usize..1024 {
        let winner = 1 + seed % 64;
        let loser = 1 + (winner + seed / 64) % 64;
        let mut events = vec![("compare", loser), ("compare", winner)];
        let mut others: Vec<_> = (1..=64).filter(|&w| w != winner && w != loser).collect();
        others.rotate_left(seed % 62);
        let cut = seed % 63;
        for &w in &others[..cut] {
            events.push(("compare", w));
        }
        events.push(("publish", winner));
        for &w in &others[cut..] {
            events.push(("compare", w));
        }
        for &w in others.iter().rev() {
            events.push(("publish", w));
        }
        events.push(("publish", loser));
        assert!(seen.insert((winner, loser)));
        let result = invoke(
            &mut agent,
            "cas_replay",
            &json!([state()[0], seed, 64, events, [loser, true, 8]]),
        );
        assert_eq!(
            result,
            json!([
                seed,
                [loser, false, 8],
                [
                    ["compare", loser],
                    ["compare", winner],
                    ["publish", winner],
                    ["publish", loser]
                ],
                [[7, 8, 64, 63], [winner], [winner]]
            ])
        );
    }
    assert_eq!(seen.len(), 1024);
}

#[test]
fn complete_race_traces_reject_duplicate_unknown_and_spurious_failures() {
    let ordered = json!([
        ["compare", 1],
        ["compare", 2],
        ["publish", 2],
        ["publish", 1]
    ]);
    for invalid in [
        json!([ordered[0], ordered[1], ordered[3], ordered[3]]),
        json!([ordered[0], ordered[2], ordered[1], ordered[3]]),
        json!([ordered[0], ordered[0], ordered[2], ordered[3]]),
        json!([ordered[0], ordered[1], ordered[2]]),
        json!([["compare", 3], ordered[1], ordered[2], ordered[3]]),
    ] {
        bad(
            "cas_replay",
            json!([state()[0], 0, 2, invalid, [1, true, 8]]),
        );
    }
    bad(
        "cas_replay",
        json!([state()[0], 0, 2, ordered, [1, false, 8]]),
    );
    assert_eq!(
        run(
            "cas_replay",
            json!([state()[0], 0, 2, ordered, [2, false, 7]])
        )[2],
        json!([["compare", 2], ["publish", 2]])
    );
}
