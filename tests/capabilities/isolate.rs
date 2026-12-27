mod isolate {
    use super::*;
    use std::sync::{Arc, RwLock, mpsc};

    const READER: [u64; 4] = [5, 1, 1, 3];

    fn before() -> Value {
        json!([5, 7, [[30, 2, 1, 9], [10, 1, 1, 3], [20, 1, 2, 1]]])
    }

    fn after() -> Value {
        json!([
            5,
            8,
            [[5, 2, 2, 12], [10, 2, 2, 4], [30, 2, 1, 9], [40, 1, 1, 2]]
        ])
    }

    fn run(name: &str, args: Value) -> Value {
        let mut agent = fresh();
        let mut r = agent
            .request(&json!([63, ["run", name, args], 4096]))
            .unwrap()[1]
            .take();
        assert!(r.get("fault").is_none(), "{name} {r}");
        let mut view = if r.get("next").is_none() {
            r["data"][0].take()
        } else {
            let mut body = String::new();
            while !r["next"].is_null() {
                let mut q = r["next"].take();
                assert_eq!(q["at"], body.len());
                q["tokens"] = 4096.into();
                q["remaining"] = 65536.into();
                r = agent.tool(&q);
                let part = r["part"].as_str().unwrap();
                assert!(!part.is_empty() && body.len() + part.len() <= 65536);
                body.push_str(part);
            }
            serde_json::from_str(&body).unwrap()
        };
        assert_eq!(view["dispatch"], false);
        assert_eq!(view["authority"], "none");
        view["preview"].take()
    }

    fn bad(name: &str, args: Value) {
        let r = fresh()
            .request(&json!([63, ["run", name, args], 1024]))
            .unwrap();
        assert_eq!(r[1]["fault"], "shape", "{name} {r}");
        assert!(r[1].get("data").is_none());
    }

    fn handle(image: &Value, reader: [u64; 4]) -> Value {
        run("epoch_share", json!([image, [reader]]))[1][0].take()
    }

    fn cohort(first: u64) -> Vec<[u64; 4]> {
        (first..first + 256).map(|i| [5, i, i, 3]).collect()
    }

    #[test]
    fn shared_root_rejects_duplicate_or_reassigned_slots_and_unissued_views() {
        let root = before();
        let readers = cohort(1);
        let out = run("epoch_share", json!([root, readers]));
        assert_eq!(out[0], 7);
        let distinct: std::collections::BTreeSet<_> = out[1]
            .as_array()
            .unwrap()
            .iter()
            .map(|h| h[1].as_str().unwrap())
            .collect();
        assert_eq!(distinct.len(), 256);
        for reader in [
            [5, 2, 1, 4],
            [5, 1, 2, 3],
            [6, 2, 2, 3],
            [5, 0, 2, 3],
            [5, 2, 2, 0],
        ] {
            bad("epoch_share", json!([root, [READER, reader]]));
        }
        bad("epoch_share", json!([root, vec![READER; 257]]));
        bad(
            "epoch_share",
            json!([[5, 7, [[3, 1, 1, 1], [3, 2, 2, 2]]], [READER]]),
        );
        bad(
            "epoch_share",
            json!([[5, 7, vec![[3, 1, 1, 1]; 257]], [READER]]),
        );
        bad(
            "epoch_share",
            json!([[5, 7, [[3, 1, 1, 1_000_000_001]]], [READER]]),
        );
    }

    #[test]
    fn pin_survives_reordering_and_preserves_repeated_and_absent_lookups() {
        let mut root = before();
        let h = handle(&root, READER);
        root[2].as_array_mut().unwrap().reverse();
        let keys = [20, 77, 10, 20, 77];
        let got = run("epoch_get", json!([root, READER, h, keys]));
        assert_eq!(
            got,
            json!([
                7,
                [[20, 1, 2, 1], null, [10, 1, 1, 3], [20, 1, 2, 1], null],
                [77, 77]
            ])
        );
        let mut torn = root.clone();
        torn[2][0][3] = json!(999);
        for other in [after(), torn] {
            bad("epoch_get", json!([other, READER, h, keys]));
        }
        for i in 0..4 {
            let mut changed = READER;
            changed[i] += 1;
            bad("epoch_get", json!([root, changed, h, keys]));
        }
    }

    #[test]
    fn pinned_scan_and_recovery_never_splice_a_recycled_cursor() {
        let old = before();
        let new = after();
        let h = handle(&old, READER);
        let first = run("epoch_page", json!([old, READER, h, null, 1]));
        let cursor = &first[2];
        assert_eq!(first[1], json!([[10, 1, 1, 3]]));
        let resume = run("epoch_recover", json!([old, READER, h, cursor]));
        assert_eq!(resume, json!(["resume", h, cursor]));
        let rest = run("epoch_page", json!([old, READER, h, resume[2], 2]));
        assert_eq!(rest, json!([7, [[20, 1, 2, 1], [30, 2, 1, 9]], null]));
        for (root, owner) in [(&new, READER), (&old, [5, 1, 1, 4]), (&old, [5, 9, 1, 4])] {
            let replacement = handle(root, owner);
            bad("epoch_page", json!([root, owner, replacement, cursor, 2]));
            let outcome = run("epoch_recover", json!([root, owner, h, cursor]));
            assert_eq!(outcome, json!(["restart", replacement, null]));
        }
        bad("epoch_page", json!([old, READER, h, [2, cursor[1]], 1]));
        bad("epoch_page", json!([old, READER, h, null, 0]));
        bad("epoch_recover", json!([new, READER, h, [1, "bad"]]));
    }

    #[test]
    fn half_open_preview_matches_enumerated_bytes_even_at_zero_hits() {
        for image in [before(), after()] {
            let h = handle(&image, READER);
            for (lo, hi) in [(0, 10), (10, 30), (10, 10), (30, 41), (20, 21)] {
                let mut rows: Vec<_> = image[2]
                    .as_array()
                    .unwrap()
                    .iter()
                    .filter(|r| (lo..hi).contains(&r[0].as_u64().unwrap()))
                    .collect();
                rows.sort_by_key(|r| r[0].as_u64());
                let first = rows.first().map(|row| &row[0]);
                let size = json!(rows).to_string().len();
                for limit in [size - 1, size, size + 1] {
                    let got = run("epoch_range", json!([image, READER, h, [lo, hi], limit]));
                    assert_eq!(
                        got,
                        json!([image[1], rows.len(), first, size, limit >= size])
                    );
                }
            }
            bad("epoch_range", json!([image, READER, h, [2, 1], 512]));
        }
    }

    #[test]
    fn secondary_hits_and_projection_columns_share_one_root() {
        let old = before();
        let new = after();
        let h = handle(&old, READER);
        let fields = ["value", "part"];
        let q = |root: &Value, pin: &Value| json!([root, READER, pin, [1, null], fields]);
        assert_eq!(
            run("epoch_project", q(&old, &h)),
            json!([7, [[10, [3, 1]], [30, [9, 2]]]])
        );
        bad("epoch_project", q(&new, &h));
        let fresh = handle(&new, READER);
        assert_eq!(
            run("epoch_project", q(&new, &fresh)),
            json!([8, [[30, [9, 2]], [40, [2, 1]]]])
        );
        let one = run("epoch_project", json!([old, READER, h, [1, 2], ["value"]]));
        assert_eq!(one, json!([7, [[30, [9]]]]));
        bad(
            "epoch_project",
            json!([old, READER, h, [1, null], ["value", "value"]]),
        );
    }

    #[test]
    fn commit_ack_waits_for_a_fresh_root_of_the_same_host_view() {
        let old = before();
        let new = after();
        let get = |roots: Value| run("epoch_ack", json!([READER, [5, 8], roots]));
        assert_eq!(get(json!([])), json!(["wait", 8]));
        assert_eq!(get(json!([old])), json!(["wait", 8]));
        let ready = get(json!([new, old]));
        assert_eq!(ready, json!(["ready", handle(&new, READER)]));
        let rows = run("epoch_get", json!([new, READER, ready[1], [10, 20, 40]]));
        assert_eq!(rows, json!([8, [[10, 2, 2, 4], null, [40, 1, 1, 2]], [20]]));
        bad("epoch_ack", json!([READER, [6, 8], [new]]));
        bad("epoch_ack", json!([READER, [5, 8], [[6, 10, []]]]));
        bad("epoch_ack", json!([READER, [5, 8], [new, new]]));
    }

    #[test]
    fn delta_ignores_restorations_and_unwatched_keys_across_compaction() {
        let old = before();
        let mut new = after();
        let a = json!([old, handle(&old, READER)]);
        let b = json!([new, handle(&new, READER)]);
        let q = |a: &Value, b: &Value| json!([READER, a, b, [40, 30, 20, 10, 99]]);
        let changes = run("epoch_delta", q(&a, &b));
        assert_eq!(
            changes,
            json!({"from":7,"to":8,"added":[[40,1,1,2]],"changed":[[10,2,2,4]],"removed":[20]})
        );
        bad("epoch_delta", q(&b, &a));
        new[1] = json!(7);
        let fork = json!([new, handle(&new, READER)]);
        bad("epoch_delta", q(&a, &fork));
        let mut restored = before();
        restored[1] = json!(9);
        restored[2].as_array_mut().unwrap().reverse();
        let c = json!([restored, handle(&restored, READER)]);
        let none = run("epoch_delta", q(&a, &c));
        assert_eq!(
            none,
            json!({"from":7,"to":9,"added":[],"changed":[],"removed":[]})
        );
    }

    #[test]
    fn partitions_preserve_group_order_and_checked_totals() {
        let mut old = before();
        old[2][0][3] = json!(1_000_000_000);
        let mut new = old.clone();
        new[1] = 8.into();
        new[2][0][1] = 1.into();
        let summarize = |image: &Value, parts: &[u64]| {
            let job = json!([image, READER, handle(image, READER), parts, [2, 9, 1]]);
            run("epoch_summary", job)
        };
        let expected = json!([[2, 1, 1], [9, 0, 0], [1, 2, 1_000_000_003]]);
        assert_eq!(summarize(&old, &[1, 2])[1], expected);
        assert_eq!(summarize(&new, &[2, 1])[1], expected);
        assert_eq!(summarize(&old, &[1])[1][2], json!([1, 1, 3]));
        assert_eq!(summarize(&new, &[1])[1][2], json!([1, 2, 1_000_000_003]));
        bad(
            "epoch_summary",
            json!([new, READER, handle(&old, READER), [1], [1]]),
        );
        bad(
            "epoch_summary",
            json!([old, READER, handle(&old, READER), [1, 1], [1]]),
        );
    }

    #[test]
    fn handoff_keeps_paused_epochs_until_the_last_replacement_leaves() {
        let image = before();
        let old = cohort(1);
        let new = cohort(257);
        let pins = run("epoch_share", json!([image, old]));
        let cursor = run("epoch_page", json!([image, old[0], pins[1][0], null, 1]))[2].take();
        let mut outgoing: Vec<_> = old
            .iter()
            .enumerate()
            .map(|(i, h)| json!([h, pins[1][i], null]))
            .collect();
        outgoing[0][2] = cursor.clone();
        let roots = json!([image, after()]);
        let got = run("epoch_handoff", json!([roots, outgoing, new]));
        assert_eq!(got["release_revisions"], json!([]));
        let expected = run("epoch_share", json!([image, new]));
        for i in 0..256 {
            assert_eq!(got["replacements"][i][0], expected[1][i]);
        }
        let bound = &got["replacements"][0];
        let rest = run(
            "epoch_page",
            json!([image, new[0], bound[0], bound[1], 256]),
        );
        assert_eq!(rest, json!([7, [[20, 1, 2, 1], [30, 2, 1, 9]], null]));
        bad("epoch_page", json!([image, new[0], bound[0], cursor, 1]));
        bad("epoch_handoff", json!([roots, outgoing, old]));
        let released = run(
            "epoch_handoff",
            json!([roots, outgoing, vec![Value::Null; 256]]),
        );
        assert_eq!(released["release_revisions"], json!([7]));
    }

    #[test]
    fn two_hundred_fifty_six_readers_hold_one_epoch_across_publication() {
        let readers = cohort(1);
        let snapshot = |rev, left, right| {
            let image = json!([5, rev, [[10, 1, 1, left], [20, 1, 1, right]]]);
            let handles = run("epoch_share", json!([image, readers]))[1].take();
            let compiled = wtn_zyme::Epochs::open(&json!([image])).unwrap();
            assert_eq!(
                compiled
                    .run(&json!([[960, rev, readers]]), &json!(65536))
                    .unwrap()[2][0][1],
                handles
            );
            Arc::new((image, handles, compiled))
        };
        let live = RwLock::new(snapshot(7, 3, 1));
        let update = snapshot(8, 4, 2);
        std::thread::scope(|scope| {
            let (notify, ready) = mpsc::channel();
            let mut starts = Vec::new();
            for (i, owner) in readers.iter().enumerate() {
                let (step, permit) = mpsc::channel();
                starts.push(step);
                let shared = &live;
                let notify = notify.clone();
                scope.spawn(move || {
                    let pinned = Arc::clone(&shared.read().unwrap());
                    notify.send(()).unwrap();
                    drop(notify);
                    if permit.recv().is_err() {
                        return;
                    }
                    let racing = Arc::clone(&shared.read().unwrap());
                    if permit.recv().is_err() {
                        return;
                    }
                    let acknowledged = Arc::clone(&shared.read().unwrap());
                    let read = |view: &(Value, Value, wtn_zyme::Epochs)| {
                        let req = json!([view.0, owner, view.1[i], [10, 20, 10]]);
                        let result = run("epoch_get", req);
                        let batch = view
                            .2
                            .run(
                                &json!([[961, view.0[1], owner, view.1[i], [10, 20, 10]]]),
                                &json!(1024),
                            )
                            .unwrap();
                        assert_eq!(batch[2][0], result);
                        assert_eq!(result[1][0], result[1][2]);
                        json!([result[0], result[1][0][3], result[1][1][3]])
                    };
                    let old = json!([7, 3, 1]);
                    let new = json!([8, 4, 2]);
                    assert_eq!(read(&pinned), old);
                    let observed = read(&racing);
                    assert!(observed == old || observed == new);
                    assert_eq!(read(&acknowledged), new);
                });
            }
            drop(notify);
            assert_eq!(ready.iter().count(), 256);
            assert_eq!(Arc::strong_count(&live.read().unwrap()), 257);
            for signal in &starts {
                signal.send(()).unwrap();
            }
            *live.write().unwrap() = update;
            for signal in starts {
                signal.send(()).unwrap();
            }
        });
    }
}
