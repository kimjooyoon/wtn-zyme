fn suffix(flush: usize) -> Value {
    json!([
        74,
        flush,
        [
            [9, 30, 1, "aa"],
            [9, 0, 2, "0001"],
            [9, 30, 1, "aa"],
            [9, 0, 2, "0001"],
            [2, 6, 1, "bb"],
            [2, 7, 1, "cc"],
            [2, 8, 1, "dd"],
            [2, 0, 2, "0003"],
            [1, 10, 1, "ee"],
            [1, 0, 2, "0001"]
        ]
    ])
}

fn anchor(flush: usize) -> Value {
    preview("crash_group", json!([suffix(flush), history()]))[3].take()
}

#[test]
fn selector_ignores_unfinished_switches_foreign_history_and_displaced_roots() {
    let base = anchor(0);
    let old = anchor(15);
    let newest = anchor(59);
    let interrupted = anchor(74);
    let foreign = preview("crash_group", json!([suffix(74), "b".repeat(64)]))[3].take();
    let displaced = json!([history(), 74, old[2]]);
    let choices = json!([
        [newest, true],
        [old, true],
        [interrupted, false],
        [foreign, true],
        [displaced, true]
    ]);
    let result = preview("crash_checkpoint", json!([suffix(74), history(), choices]));
    assert_eq!(result, newest);
    assert_eq!(result[1], 59);
    assert_eq!(
        preview("crash_checkpoint", json!([suffix(58), history(), choices])),
        old
    );
    assert_eq!(
        preview("crash_checkpoint", json!([suffix(14), history(), choices])),
        base
    );
    assert_eq!(
        preview("crash_suffix", json!([suffix(74), history(), result])),
        json!([1])
    );
    for bad in [foreign, displaced] {
        assert_eq!(
            preview("crash_suffix", json!([suffix(74), history(), bad])),
            json!(["quarantine", "checkpoint"])
        );
    }
    invalid(
        "crash_checkpoint",
        json!([suffix(74), history(), [[newest, 1]]]),
    );
}

#[test]
fn overlapping_identical_groups_are_counted_once_but_conflicts_cannot_hide_a_new_intent() {
    let old = anchor(15);
    let image = preview("crash_group", json!([suffix(74), history()]));
    assert_eq!(image[0], "aabbccddee");
    assert_eq!(image[1], json!([[30, 1], [6, 2], [7, 3], [8, 4], [10, 5]]));
    assert_eq!(anchor(30), old);
    for (flush, expect) in [
        (30, json!([])),
        (58, json!([])),
        (59, json!([2])),
        (74, json!([2, 1])),
    ] {
        assert_eq!(
            preview("crash_suffix", json!([suffix(flush), history(), old])),
            expect
        );
    }
    assert_eq!(
        preview("crash_diff", json!([image[0], "aabbcc00ee", image[1]])),
        json!([[8, 3, 4]])
    );
    for (k, value) in [(1, json!(31)), (3, json!("bb"))] {
        let mut input = suffix(74);
        input[2][2][k] = value;
        assert_eq!(
            preview("crash_suffix", json!([input, history(), old])),
            json!(["quarantine", 15, "conflict"])
        );
    }
}

fn rebuild(input: &Value, root: &Value, cursor: &Value, budget: usize) -> Value {
    preview(
        "crash_rebuild",
        json!([input, history(), root, cursor, budget]),
    )
}

fn open(input: &Value, root: &Value, report: &Value, images: [&str; 3]) -> Value {
    preview(
        "crash_open",
        json!([
            input,
            history(),
            root,
            report,
            images[0],
            images[1],
            images[2]
        ]),
    )
}

#[test]
fn each_member_budget_converges_to_the_serial_image_without_exposing_a_partial_group() {
    let log = suffix(74);
    let old = anchor(15);
    let serial = "aabbccddee";
    let all = rebuild(&log, &old, &Value::Null, 64);
    assert_eq!(all[0], "done");
    assert_eq!(all[1], serial);
    for limit in 1..=4 {
        let mut cursor = Value::Null;
        for total in (limit..=4 + limit).step_by(limit) {
            let view = rebuild(&log, &old, &cursor, limit);
            if total >= 4 {
                assert_eq!(view, all);
                assert_eq!(
                    open(&log, &old, &view, [serial; 3]),
                    json!(["stable", serial])
                );
                break;
            }
            assert_eq!(view[0], "more");
            assert_eq!(view[1], if total < 3 { "aa" } else { "aabbccdd" });
            assert_eq!(view[2][0], 1 + total / 3);
            assert_eq!(view[2][1], total % 3);
            assert_eq!(
                open(&log, &old, &view, [serial; 3]),
                json!(["hold", "incomplete"])
            );
            cursor = view[2].clone();
        }
    }
    let pending = suffix(66);
    let view = rebuild(&pending, &old, &Value::Null, 64);
    assert_eq!(
        open(&pending, &old, &view, ["aabbccdd"; 3]),
        json!(["hold", "uncommitted"])
    );
}

#[test]
fn compiled_agent_resumes_a_retained_cursor_only_against_its_pinned_suffix() {
    let mut agent = fresh();
    let root = anchor(15);
    let first = raw(
        &mut agent,
        "crash_rebuild",
        json!([suffix(74), history(), root, null, 1]),
    );
    assert_eq!(first["data"][0]["preview"][1], "aa");
    let path = json!([first["ref"], 0, "preview", 2]);
    for changed in [false, true] {
        let mut input = suffix(74);
        if changed {
            input[2][6][3] = json!("ff");
        }
        let args = json!([input,history(),root,{"2":path},3]);
        let task = json!([63, ["scoped", "crash_rebuild", args, [[3, path]]], 4096]);
        let r = agent.request(&task).unwrap();
        if changed {
            assert_eq!(r[1]["fault"], "shape", "{r}");
            assert!(r[1].get("data").is_none());
        } else {
            let done = &r[1]["data"][0]["preview"];
            assert_eq!(done[0], "done", "{r}");
            assert_eq!(done[1], "aabbccddee");
        }
    }
}

#[test]
fn invalid_cursors_and_budgets_cannot_skip_members_or_restart_under_another_root() {
    let root = anchor(15);
    let view = rebuild(&suffix(74), &root, &Value::Null, 1);
    for (k, bad) in [
        (0, json!(2)),
        (1, json!(2)),
        (1, json!(3)),
        (2, json!("f".repeat(64))),
    ] {
        let mut cursor = view[2].clone();
        cursor[k] = bad;
        invalid(
            "crash_rebuild",
            json!([suffix(74), history(), root, cursor, 2]),
        );
    }
    invalid(
        "crash_rebuild",
        json!([suffix(74), history(), anchor(0), view[2], 2]),
    );
    for budget in [0, 65] {
        invalid(
            "crash_rebuild",
            json!([suffix(74), history(), root, null, budget]),
        );
    }
}

#[test]
fn either_reopen_or_a_forged_completion_forces_quarantine() {
    let log = suffix(74);
    let root = anchor(15);
    let mut view = rebuild(&log, &root, &Value::Null, 4);
    let serial = "aabbccddee";
    for (i, reason) in ["serial", "first", "second"].into_iter().enumerate() {
        let mut images = [serial; 3];
        images[i] = "aabbccddef";
        assert_eq!(
            open(&log, &root, &view, images),
            json!(["quarantine", reason])
        );
    }
    view[1] = json!("aa");
    assert_eq!(
        open(&log, &root, &view, ["aa"; 3]),
        json!(["quarantine", "rebuild"])
    );
    let forged = rebuild(&log, &anchor(59), &Value::Null, 4);
    assert_eq!(
        open(&log, &root, &forged, [serial; 3]),
        json!(["quarantine", "rebuild"])
    );
}
