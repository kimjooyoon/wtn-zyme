#[test]
fn read_plans_preserve_every_cursor_tail_and_header_across_both_hosts() {
    let mut agent = Agent::open(None).unwrap();
    let rev = "01".repeat(32);
    let rows = json!([[2, 9, 0, 6]]);
    let inputs = json!([[2, 9, 0, 2, 4]]);
    let job: Value = serde_json::from_str(include_str!("../../bridge/program.json")).unwrap();
    let pattern = json!([[9], [9, 0], [65535, 65535], [0, 1], [65535]]);
    let bytes = |v: &Value| serde_json::to_vec(v).unwrap().len();
    for total in [1, 2, 5, 6, 14, 15, 17, 99, 100, 101] {
        let asks = Value::Array((0..total).map(|i| pattern[i % 5].clone()).collect());
        for kind in [1, 2] {
            let plan = drive(&mut agent, json!([64, kind, asks]));
            assert_eq!(
                plan[1],
                json!([total, total.min(5), bytes(&asks), bytes(&plan[2])])
            );
            assert_eq!(
                task(&mut agent, json!(["run", "plan_reads", [kind, asks]]))["data"][0],
                plan
            );
            if kind == 1 {
                assert!(bytes(&plan[2]) <= bytes(&asks));
                assert_eq!(
                    plan[2] == asks,
                    total <= 6 && bytes(&asks) <= bytes(&json!([1, total, pattern]))
                );
            }
            for host in [74, 76] {
                let mut full = drive(&mut agent, json!([64, host, rev, rows, asks]));
                if kind == 2 {
                    full[3] = Value::Null;
                }
                assert_eq!(
                    drive(&mut agent, json!([64, host, rev, rows, plan[2]])),
                    full
                );
                assert_eq!(
                    drive(&mut agent, json!([64, host, rev, job, inputs, plan[2]])),
                    full
                );
            }
        }
    }
    let header = drive(
        &mut agent,
        json!([64, 76, rev, rows, [2, 65536, [[65535, 65535]]]]),
    );
    assert_eq!(header[2][2], 65536);
    assert_eq!(
        header[2][4],
        "deposit a9 6\n".len() + 65536 * "balance a65535 c65535\n".len()
    );
    assert!(header[3].is_null() && bytes(&header) < 200);
    assert_eq!(
        task(
            &mut agent,
            json!([
                "run",
                "commit_view",
                [76, rev, rows, [2, 65536, [[65535, 65535]]]]
            ])
        )["data"],
        json!([header])
    );
    for bad in [
        json!([0, 1, [[1]]]),
        json!([3, 1, [[1]]]),
        json!([1, 0, [[1]]]),
        json!([1, 1, [[0], [1]]]),
        json!([2, 3, []]),
        json!([1, 65537, [[0]]]),
        json!([2, 3, [[0], [65536]]]),
        json!([1, 2, [[0], [1, 65536]]]),
        json!([2, 3, [[0], [1, 2, 3]]]),
        json!([2, 3, [1, 1, [[1]]]]),
        json!([2, 1, [[1]], 0]),
        json!([2, -1, [[1]]]),
        json!([2, "1", [[1]]]),
    ] {
        assert!(agent.request(&json!([64, 76, rev, rows, bad])).is_err());
    }
    for bad in [
        json!([64, 0, [[1]]]),
        json!([64, 1, []]),
        json!([64, 2, [[0], [65536]]]),
        json!([64, 1, [[0, null]]]),
    ] {
        assert!(agent.request(&bad).is_err());
    }
}

#[test]
fn actor_periods_never_imply_cursor_or_permit_reuse() {
    use wtn_zyme::book::{MAX_EVENTS, post::Reads};
    for end in [0, 1, 65, 513, 32770, MAX_EVENTS - 1, MAX_EVENTS] {
        let mut reads = Reads::default();
        let at = |i: usize| {
            let id = if i == end { 65535 } else { (i % 64) as u16 };
            let cursor = match i % 7 {
                0 => Some(0),
                4 => Some(i as u16),
                _ => None,
            };
            (id, cursor)
        };
        for i in 0..MAX_EVENTS {
            let (who, from) = at(i);
            reads.push(who, from).unwrap();
        }
        assert_eq!(reads.push(0, None), Err((4, MAX_EVENTS)));
        if end == MAX_EVENTS {
            assert_eq!(reads.layout()[1], 64);
        }
        if end == MAX_EVENTS - 1 {
            assert_eq!(reads.layout()[1], MAX_EVENTS);
        }
        assert!(reads.replay().eq((0..MAX_EVENTS).map(at)));
    }
}

#[test]
fn overlapping_read_plans_choose_the_shortest_exact_period() {
    let mut agent = Agent::open(None).unwrap();
    let atoms = [json!([9]), json!([9, 0]), json!([65535, 65535])];
    let bytes = |v: &Value| serde_json::to_vec(v).unwrap().len();
    for n in 1..=8 {
        for mut bits in 0..3usize.pow(n) {
            let asks: Vec<_> = (0..n)
                .map(|_| {
                    let atom = atoms[bits % 3].clone();
                    bits /= 3;
                    atom
                })
                .collect();
            let len = asks.len();
            let p = (1..=len)
                .find(|&p| (p..len).all(|i| asks[i] == asks[i % p]))
                .unwrap();
            let literal = Value::Array(asks);
            for kind in [1, 2] {
                let cycle = json!([kind, len, &literal.as_array().unwrap()[..p]]);
                let best = if kind == 1 && bytes(&literal) <= bytes(&cycle) {
                    &literal
                } else {
                    &cycle
                };
                let row = drive(&mut agent, json!([64, kind, literal]));
                assert_eq!(row[1], json!([len, p, bytes(&literal), bytes(best)]));
                assert_eq!(row[2], *best);
            }
        }
    }
}

#[test]
fn repeated_prefix_is_bound_to_every_query_and_last_divergence() {
    let mut agent = Agent::open(None).unwrap();
    let rev = "02".repeat(32);
    let ops = json!([[2, 9, 0, 6]]);
    let n = wtn_zyme::book::MAX_EVENTS;
    let scope: Value = serde_json::from_str(include_str!("../../proof/ledger/scope.json")).unwrap();
    let evidence = &scope["kernel"]["commit_view"]["overlap"];
    let pattern = &evidence["queries"][2];
    assert_eq!(evidence["op"], 64);
    assert_eq!(evidence["queries"], json!([1, n, [[9], [9, 0], [9]]]));
    let mut rows = Value::Array((0..n).map(|i| pattern[i % 3].clone()).collect());
    let bytes = serde_json::to_vec(&rows).unwrap().len();
    assert_eq!(evidence["prior"][1], json!([n, n, bytes, bytes]));
    for kind in [1, 2] {
        let plan = drive(&mut agent, json!([64, kind, rows]));
        assert_eq!(plan[1], evidence["observed"]);
        assert_eq!(
            plan[1],
            json!([n, 3, bytes, serde_json::to_vec(&plan[2]).unwrap().len()])
        );
        assert_eq!(plan[2], json!([kind, n, pattern]));
        for mode in [74, 76] {
            let mut expected = drive(&mut agent, json!([64, mode, rev, ops, rows]));
            if kind == 2 {
                expected[3] = Value::Null;
            }
            assert_eq!(
                drive(&mut agent, json!([64, mode, rev, ops, plan[2]])),
                expected
            );
        }
    }
    rows[n - 1] = json!([9, 65535]);
    let stopped = drive(&mut agent, json!([64, 1, rows]));
    assert_eq!(stopped[1][1], n);
    assert_eq!(stopped[2], rows);
    rows[n - 1] = json!([9, 65536]);
    assert!(agent.request(&json!([64, 1, rows])).is_err());
}

#[test]
fn projected_period_keeps_actor_and_page_even_across_suffix_changes() {
    use wtn_zyme::book::{Book,post::Reads};
    let mut book=Book::<64,true>::default();
    for a in [1,65,129,193,257,321,385,449,513] {
        assert_eq!(book.apply([2,a,0,10000]).unwrap()[0],1);
    }
    for id in 0..107 {
        assert_eq!(book.apply([5,1,10000+id,10]).unwrap()[0],1);
    }
    let h=book.holdings();
    let row=|who,from| {
        let (items,more)=h.page(who,from);
        (who,book.balance(who),items.collect::<Vec<_>>(),more)
    };
    for period in 1..=9{
        for len in [15,16,17,79,257,1025]{
            let mut q=Reads::default();
            for i in 0..len {
                let who=1+64*(i%period);
                q.push(who as u16,if i%2==0{Some(0)}else{None}).unwrap();
            }
            assert_eq!(h.period(q.queries()),(len>=16&&period<=8).then_some(period));
            let tape=q.queries().take(period).map(|(w,c)|row(w,c.unwrap_or(0))).collect::<Vec<_>>();
            for (i,(who,from)) in q.queries().enumerate(){
                assert_eq!(tape[i%period],row(who,from.unwrap_or(0)));
            }
            q.push(65535,None).unwrap();
            assert_eq!(h.period(q.replay()),None);
        }
    }
    let mut q=Reads::default();
    for i in 0..65_535 {
        q.push(1,Some(if i%2==0 {1}else{10000})).unwrap();
    }
    assert_eq!(h.period(q.queries()),Some(1));
    q.push(1,Some(10050)).unwrap();
    assert_eq!(h.period(q.queries()),None);
    assert_eq!(q.queries().collect::<Vec<_>>(),q.replay().collect::<Vec<_>>());
}
