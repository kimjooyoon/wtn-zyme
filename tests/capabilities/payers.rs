mod payers {
    use super::covplan::{invoke, reject, vector};
    use super::*;

    const PIN: [u64; 2] = [5, 7];
    fn pages() -> Value {
        json!([
            [5, 7, 0, [[1, 7, 0, 0, 0]], 2],
            [5, 7, 2, [[2, 9, 1, 60, 1]], 0]
        ])
    }

    #[test]
    fn payer_examples() {
        let rows = json!([[1, 7, 0, 0, 0], [2, 9, 1, 60, 1]]);
        vector(
            131,
            "payer_chain",
            json!([PIN, pages()]),
            json!({"rows":rows,"next":0,"terminal":true}),
        );
        vector(
            132,
            "payer_reconcile",
            json!([PIN, pages(), [1, 2]]),
            json!({"offers":rows}),
        );
        vector(
            133,
            "payer_index",
            json!([rows]),
            json!({"owners":[[7,0],[9,1]],"active":1,"counted":57}),
        );
        vector(134, "payer_role", json!([7, rows]), json!(["left", 1, 57]));
        vector(
            135,
            "payer_witness",
            json!([9, PIN, pages()]),
            json!(["active", [2, 1, 0]]),
        );
        vector(
            136,
            "payer_delta",
            json!([
                PIN,
                rows,
                8,
                [[5, 8, [[2, 9, 1, 0, 0, 0], [3, 7, null, 1, 21, 5]]]]
            ]),
            json!({"owners":[[7,1],[9,0]],"active":1,"counted":19,"revision":8}),
        );
        vector(
            137,
            "payer_pack",
            json!([PIN, [[9, 1], [7, 0], [9, 2]], 0]),
            json!([PIN, 0, [[7, 0], [9, 3]]]),
        );
        vector(
            138,
            "payer_batch",
            json!([[9, 7, 3, 9], PIN, [PIN, 0, [[7, 0], [9, 3]]]]),
            json!(["active", "left", "absent", "active"]),
        );
        vector(
            139,
            "payer_budget",
            json!([7, PIN, pages(), 2]),
            json!(["clear", null]),
        );
        vector(
            140,
            "payer_evidence",
            json!([9, PIN, pages()]),
            json!({"role":"active","witness":[2,1,0],"terminal_proof":null,"active":1,"counted":57,"next":0}),
        );
    }

    #[test]
    fn identifiers_revisions_gaps_and_owner_conflicts_stop_at_the_bad_page() {
        for (column, value) in [(0, 6), (1, 8), (2, 3)] {
            let mut p = pages();
            p[1][column] = value.into();
            reject("payer_chain", json!([PIN, p]));
            assert_eq!(
                invoke("payer_reconcile", json!([PIN, p, [1, 2]])),
                json!({"refetch":2})
            );
        }
        let mut p = pages();
        p[1][3][0][0] = 1.into();
        reject("payer_chain", json!([PIN, p]));
        assert_eq!(
            invoke("payer_reconcile", json!([PIN, p, [1, 2]])),
            json!({"refetch":1})
        );
        reject("payer_reconcile", json!([PIN, pages(), [1, 1]]));
        reject("payer_index", json!([[[1, 7, 1, 1, 99]]]));
        reject(
            "payer_role",
            json!([7, [[1, 7, "funding", 999_999_991, 10]]]),
        );
    }

    #[test]
    fn payer_evidence_matrix_keeps_rejoins_and_departures_distinct() {
        let mut cases = 0;
        for (role, label) in ["active", "left", "absent", "active"].iter().enumerate() {
            for width in [1, 2, 3, 5] {
                for pos in [0, 1, 3, 6, 9] {
                    let mut rows: Vec<_> = (1..=10).map(|id| [id, 9, 1, 20, 0]).collect();
                    if role != 2 {
                        rows[pos][1] = 7;
                    }
                    if role == 1 {
                        rows[pos][2] = 0;
                    }
                    if role == 3 {
                        rows[(pos + 1) % 10] = [((pos + 1) % 10) + 1, 7, 0, 0, 0];
                    }
                    let mut p = Vec::new();
                    for (i, chunk) in rows.chunks(width).enumerate() {
                        let next = rows.get((i + 1) * width).map_or(0, |row| row[0]);
                        let start = if i == 0 { 0 } else { chunk[0][0] };
                        p.push(json!([5, 7, start, chunk, next]));
                    }
                    let view = invoke("payer_evidence", json!([7, PIN, p]));
                    assert_eq!(view["role"], *label);
                    if *label == "active" {
                        assert_eq!(view["witness"], json!([pos + 1, pos / width, pos % width]));
                        assert!(view["terminal_proof"].is_null());
                    } else {
                        assert!(view["witness"].is_null());
                        assert_eq!(view["terminal_proof"].as_str().unwrap().len(), 64);
                    }
                    cases += 1;
                }
            }
        }
        assert_eq!(cases, 80);
    }

    #[test]
    fn last_of_sixteen_full_pages_can_contain_the_only_veto() {
        let mut p = vec![];
        for i in 0..16 {
            let rows: Vec<_> = (1..=64)
                .map(|j| {
                    let id = 64 * i + j;
                    [id, 7, i32::from(id == 1024), 60, 0]
                })
                .collect();
            p.push(json!([
                5,
                7,
                if i == 0 { 0 } else { 64 * i + 1 },
                rows,
                if i < 15 { 64 * i + 65 } else { 0 }
            ]));
        }
        assert_eq!(
            invoke("payer_witness", json!([7, PIN, p])),
            json!(["active", [1024, 15, 63]])
        );
        assert_eq!(
            invoke("payer_budget", json!([7, PIN, &p[..1], 2])),
            json!(["next", 65])
        );
        assert_eq!(
            invoke("payer_budget", json!([7, PIN, &p[..2], 2])),
            json!(["defer", null])
        );
        assert_eq!(
            invoke("payer_budget", json!([9, PIN, pages(), 2])),
            json!(["veto", null])
        );
        assert_eq!(
            invoke("payer_evidence", json!([7, PIN, &p[..2]]))["role"],
            "unknown"
        );
        reject("payer_budget", json!([7, PIN, &p[..3], 2]));
        let mut large = p.clone();
        large[0][3]
            .as_array_mut()
            .unwrap()
            .push(json!([65, 7, 1, 10, 0]));
        reject("payer_witness", json!([7, PIN, large]));
        p.push(p[0].clone());
        reject("payer_chain", json!([PIN, p]));
    }

    #[test]
    fn partial_or_private_subjects_cannot_prove_absence() {
        let rows = json!([
            [1, 7, "cancelled", 0, 0],
            [2, 7, "paid", 60, 0],
            [3, 7, "ignored", 60, 0],
            [4, null, "funding", 60, 0]
        ]);
        assert_eq!(
            invoke("payer_role", json!([7, rows])),
            json!(["unknown", 1, 57])
        );
        let partial = invoke("payer_pack", json!([PIN, [[9, 1], [7, 0]], 42]));
        assert_eq!(
            invoke("payer_batch", json!([[7, 8, 9, null], PIN, partial])),
            json!(["unknown", "unknown", "active", "unknown"])
        );
        reject("payer_batch", json!([[7], [5, 8], partial]));
        reject("payer_batch", json!([[7], PIN, [PIN, 0, [[7, 1], [7, 0]]]]));
        reject("payer_pack", json!([PIN, [["x".repeat(101), 1]], 0]));
    }

    #[test]
    fn delta_requires_every_revision_and_the_original_owner() {
        let rows = json!([[1, 7, 1, 60, 0], [2, 7, 1, 20, 0]]);
        let cancel = json!([5, 8, [[1, 7, 1, "cancelled", 0, 0]]]);
        let last = json!([5, 9, [[2, 7, 1, "paid", 20, 0]]]);
        let apply = |rev, changes| invoke("payer_delta", json!([PIN, rows, rev, changes]));
        assert_eq!(apply(8, json!([cancel]))["owners"], json!([[7, 1]]));
        assert_eq!(apply(9, json!([cancel, last]))["active"], 0);
        for chain in [
            json!([last]),
            json!([cancel]),
            json!([[5, 8, [[1, 8, 1, 0, 0, 0]]], last]),
        ] {
            assert_eq!(apply(9, chain), json!({"rescan":true}));
        }
    }

    #[test]
    fn exact_compact_limit_keeps_every_owner() {
        for size in [65535usize, 65536, 65537] {
            let mut owners: Vec<_> = (0..650).map(|i| (format!("p{i:03}"), 1)).collect();
            let extra = size - serde_json::to_vec(&(PIN, 0, &owners)).unwrap().len();
            for (i, (name, _)) in owners.iter_mut().enumerate() {
                name.push_str(&"a".repeat(extra / 650 + usize::from(i < extra % 650)));
            }
            let packed = invoke("payer_pack", json!([PIN, owners, 0]));
            if size > 65536 {
                assert_eq!(packed, json!({"hold":"size","bytes":size}));
            } else {
                assert_eq!(serde_json::to_vec(&packed).unwrap().len(), size);
                assert_eq!(packed[2], json!(owners));
                let status = invoke(
                    "payer_batch",
                    json!([[owners[649].0, "other"], PIN, packed]),
                );
                assert_eq!(status, json!(["active", "absent"]));
            }
        }
    }
}
