mod coalesce {
    use super::findex::{bad, run};
    use super::*;
    use sha2::{Digest, Sha256};

    pub(super) fn invoke(agent: &mut Agent, name: &str, args: &Value) -> Value {
        let mut reply = agent
            .tool(&json!({"call":"task","args":["run",name,args],"tokens":4096,"remaining":65536}));
        assert_eq!(reply["n"], 1, "{name} {reply}");
        assert!(reply.get("fault").is_none() && reply.get("next").is_none());
        let row = &mut reply["data"][0];
        assert_eq!(row["authority"], "none");
        assert_eq!(row["dispatch"], false);
        assert!(row.get("preview").is_some());
        row["preview"].take()
    }

    pub(super) fn case(rank: u16, name: &str, mut args: Value, want: Value) {
        let result = invoke(&mut fresh(), name, &args);
        assert_eq!(result, want, "{name}");
        println!("\n{}", json!([rank, name, args, result]));
        args.as_array_mut().unwrap().push(Value::Null);
        bad(name, args);
    }

    #[test]
    fn linked_tasks_and_exact_dependencies() {
        super::findex::linked(
            "queue_coalescing",
            1060,
            [
                ("single_flight_read", None),
                ("scope_batch_partition", Some(0)),
                ("scope_epoch_fence", Some(0)),
                ("bulk_ticket_status", Some(0)),
                ("waiter_withdrawal", Some(0)),
                ("admission_preview", Some(0)),
                ("sealed_result_join", Some(3)),
                ("fragment_resume", Some(3)),
                ("projection_union", Some(1)),
                ("drain_watermark", Some(3)),
            ],
        );
    }

    fn shared() -> Value {
        json!([[11, 1, 7, 3, 4], [12, 1, 7, 3, 4], [13, 1, 7, 3, 4]])
    }

    fn sealed() -> Value {
        json!([11, 1, 7, 3, 4, 91])
    }

    fn cursor(ticket: u64, body: &str, at: usize) -> Value {
        let input = serde_json::to_vec(&json!([sealed(), ticket, body, at])).unwrap();
        json!([ticket, at, hex::encode(Sha256::digest(input))])
    }

    #[test]
    fn interleaved_examples() {
        let reads = json!([
            [11, 1, 7, 3, 4],
            [21, 2, 7, 3, 4],
            [12, 1, 7, 3, 4],
            [13, 1, 7, 3, 20]
        ]);
        let done = json!([[21, 2, 7, 3, 4, 92], sealed()]);
        case(
            151,
            "q_flight",
            json!([reads]),
            json!([[11, 11], [21, 21], [12, 11], [13, 13]]),
        );
        case(
            152,
            "q_pack",
            json!([reads, [3, 4, 3, 2], 5]),
            json!([[1, 7, 5, [[11, [0, 2]], [13, [3]]]], [2, 7, 4, [[21, [1]]]]]),
        );
        case(
            153,
            "q_epoch",
            json!([reads, [1, 3, 2, 2], [[1, 2], [2, 3]]]),
            json!([[21, 13], [[11, 2], [12, 2]]]),
        );
        case(
            154,
            "q_tickets",
            json!([reads, done]),
            json!([[[11, 91], [21, 92], [12, 91]], [13]]),
        );
        case(
            155,
            "q_withdraw",
            json!([shared(), [11]]),
            json!([12, [12, 13], false]),
        );
        case(
            156,
            "q_admit",
            json!([[reads[0]], [reads[2], reads[1], reads[3]], 0, 2]),
            json!([[[12, 11]], [21, 13]]),
        );
        case(
            157,
            "q_late",
            json!([shared()[2], sealed()]),
            json!([13, "reuse", 91]),
        );
        case(
            158,
            "q_fragment",
            json!([shared(), sealed(), 12, "00aaff", null, 3, 1]),
            json!(["00aaff", cursor(12, "00aaff", 1), false]),
        );
        case(
            159,
            "q_union",
            json!([reads, [[2, 4], [9], [4, 6], [3]]]),
            json!([
                [[11, [2, 4, 6]], [13, [3]], [21, [9]]],
                [
                    [11, 11, [0, 1]],
                    [21, 21, [0]],
                    [12, 11, [1, 2]],
                    [13, 13, [0]]
                ]
            ]),
        );
        case(
            160,
            "q_drain",
            json!([reads, 3, [sealed()]]),
            json!([false, [21], [13]]),
        );
    }

    #[test]
    fn full_identity_partitions_collisions_and_preserves_each_waiter_once() {
        let reads: Vec<_> = (1..=64)
            .map(|i| [i, 1 + i % 2, 7 + (i / 2) % 2, 3, 4 + 16 * ((i / 4) % 2)])
            .collect();
        let jobs = run("q_flight", json!([reads]));
        let mut done = vec![];
        for (i, r) in reads.iter().enumerate() {
            let j = reads.iter().position(|x| x[1..] == r[1..]).unwrap();
            assert_eq!(jobs[i], json!([r[0], reads[j][0]]));
            if j == i {
                done.push([r[0], r[1], r[2], r[3], r[4], r[0] + 100]);
            }
        }
        done.reverse();
        let ready = run("q_tickets", json!([reads, done]));
        assert_eq!(ready[1], json!([]));
        for i in 0..64 {
            let job = jobs[i][1].as_u64().unwrap();
            assert_eq!(ready[0][i], json!([i + 1, 100 + job]));
        }
        let mut over = reads;
        over.push([65, 1, 7, 3, 4]);
        bad("q_flight", json!([over]));
        for invalid in [
            json!([[0, 1, 7, 3, 4]]),
            json!([[1, 0, 7, 3, 4]]),
            json!([[1, 1, 7, 0, 4]]),
            json!([[1, 1, 7, 3, -1]]),
            json!([[1, 1, 7, 3, 4], [1, 2, 7, 3, 4]]),
            json!([[1, 1, 7, 3, 4, 5]]),
        ] {
            bad("q_flight", json!([invalid]));
        }
    }

    #[test]
    fn partition_and_masks_reconstruct_each_standalone_read() {
        let reads = json!([
            [1, 1, 4, 2, 1],
            [2, 2, 4, 2, 1],
            [3, 1, 4, 2, 1],
            [4, 1, 4, 3, 1],
            [5, 1, 4, 4, 1]
        ]);
        let fields = json!([[1, 5], [7], [5, 2, 1], [8], [9]]);
        let union = run("q_union", json!([reads, fields]));
        for i in 0..5 {
            let mask = &union[1][i];
            let fetch = union[0]
                .as_array()
                .unwrap()
                .iter()
                .find(|r| r[0] == mask[1])
                .unwrap();
            let standalone: Vec<_> = mask[2]
                .as_array()
                .unwrap()
                .iter()
                .map(|at| &fetch[1][at.as_u64().unwrap() as usize])
                .collect();
            assert_eq!(json!(standalone), fields[i]);
        }
        let packs = run("q_pack", json!([reads, [3, 3, 3, 2, 1], 4]));
        assert_eq!(
            packs,
            json!([
                [1, 4, 3, [[1, [0, 2]]]],
                [2, 4, 3, [[2, [1]]]],
                [1, 4, 3, [[4, [3]], [5, [4]]]]
            ])
        );
        bad("q_pack", json!([reads, [3, 3, 4, 2, 1], 4]));
        bad("q_pack", json!([reads, [3, 5, 3, 2, 1], 4]));
        bad("q_union", json!([shared(), [[1], [1, 1], [2]]]));
        bad("q_union", json!([reads, [[1]]]));
    }
    #[test]
    fn old_epochs_and_unrelated_completions_never_authorize_delivery() {
        assert_eq!(
            run("q_epoch", json!([shared(), [3, 4, 4], [[1, 4]]])),
            json!([[], [[11, 4], [12, 4], [13, 4]]])
        );
        for live in [
            json!([]),
            json!([[2, 4]]),
            json!([[1, 4], [1, 4]]),
            json!([[1, 2]]),
        ] {
            bad("q_epoch", json!([shared(), [3, 3, 3], live]));
        }
        for i in 1..5 {
            let mut late = shared()[2].clone();
            late[i] = json!(99);
            assert_eq!(
                run("q_late", json!([late, sealed()])),
                json!([13, "new", 13])
            );
            let mut foreign = sealed();
            foreign[i] = json!(99);
            bad("q_tickets", json!([shared(), [foreign]]));
        }
        bad("q_late", json!([shared()[0], sealed()]));
        bad("q_tickets", json!([shared(), [sealed(), sealed()]]));
        bad("q_tickets", json!([shared(), [[12, 1, 7, 3, 4, 98]]]));
        bad(
            "q_tickets",
            json!([
                [[11, 1, 7, 3, 4], [21, 2, 7, 3, 4]],
                [sealed(), [21, 2, 7, 3, 4, 91]]
            ]),
        );
    }

    #[test]
    fn cancellation_capacity_and_every_close_cut_partition_arrivals() {
        let q = shared();
        assert_eq!(
            run("q_withdraw", json!([q, [11, 12, 13]])),
            json!([null, [], true])
        );
        bad("q_withdraw", json!([q, [12, 12]]));
        bad("q_withdraw", json!([q, [15]]));
        bad("q_withdraw", json!([[q[0], [12, 2, 7, 3, 4]], [11]]));
        for cut in 0..=3usize {
            let result = run("q_admit", json!([[], q, 1, cut]));
            let suffix: Vec<_> = ((11 + cut)..14).collect();
            assert_eq!(result[0].as_array().unwrap().len(), cut);
            assert_eq!(result[1], json!(suffix));
            let done = if cut == 0 {
                json!([])
            } else {
                json!([sealed()])
            };
            assert_eq!(
                run("q_drain", json!([q, cut, done])),
                json!([true, [], suffix])
            );
            assert_eq!(run("q_drain", json!([q, cut, []]))[0], cut == 0);
        }
        bad("q_admit", json!([[q[1]], q, 0, 1]));
        bad("q_admit", json!([[], q, 65, 0]));
        bad("q_drain", json!([q, 4, []]));
        bad("q_drain", json!([q, 0, [sealed()]]));
    }

    #[test]
    fn blocked_sinks_advance_by_accepted_prefix_only() {
        let body = "ff0081ab";
        let frame = |ticket, at: &Value, n| json!([shared(), sealed(), ticket, body, at, 4, n]);
        let mut held = Value::Null;
        let mut bytes = String::new();
        for n in [0, 2, 0, 1, 1] {
            let part = run("q_fragment", frame(12, &held, n));
            bytes.push_str(&part[0].as_str().unwrap()[..2 * n]);
            held = part[1].clone();
            assert_eq!(held, cursor(12, body, bytes.len() / 2));
            assert_eq!(part[2], bytes == body);
            bad("q_fragment", frame(13, &held, 0));
        }
        assert_eq!(bytes, body);
        assert_eq!(run("q_fragment", frame(13, &Value::Null, 4))[2], true);
        assert_eq!(run("q_fragment", frame(12, &held, 0))[0], "");
        let mut changed = frame(12, &held, 0);
        changed[3] = json!("ff0081aa");
        bad("q_fragment", changed);
        held[1] = json!(0);
        bad("q_fragment", frame(12, &held, 1));
        bad("q_fragment", frame(12, &Value::Null, 5));
        for bad_body in ["AB".into(), "0".into(), "00".repeat(4097)] {
            bad(
                "q_fragment",
                json!([shared(), sealed(), 12, bad_body, null, 4, 0]),
            );
        }
    }
}
