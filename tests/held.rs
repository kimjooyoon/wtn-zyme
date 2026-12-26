use serde_json::{Value, json};
use wtn_zyme::{Agent, book::Book};

#[test]
fn compiled_balances_are_atomic_and_pure() {
    let mut a = Agent::open(None).unwrap();
    let job: Value = serde_json::from_str(include_str!("../bridge/program.json")).unwrap();
    let rows = json!([
        [2, 1, 0, 10, 1],
        [3, 1, 0, 1, 2],
        [5, 1, 10, 3, 7],
        [5, 1, 2, 1, 3]
    ]);
    let ask = json!([[1], [1, 2], [0], [1, 11]]);
    let reply = a.request(&json!([57, job, rows, ask])).unwrap();
    assert_eq!(
        reply,
        json!([
            57,
            [
                [0, 0, null, [[10, 3, 7], [2, 0, 4]]],
                [0, 0, null, [[2, 0, 4]]],
                [0, 0, null, []],
                [0, 0, null, [[2, 0, 4]]]
            ]
        ])
    );
    assert_eq!(
        a.request(&json!([57, job, [[2, 1, 0, 2, 3], [4, 1, 0, 8, 1]], ask])),
        Err((7, 1))
    );
    assert_eq!(
        a.request(&json!([57, job, [[2, 1, 0, u64::MAX, 1]], ask])),
        Err((7, 0))
    );
    assert_eq!(a.request(&json!([57, job, [[0]], ask])), Err((25, 0)));
    assert_eq!(
        a.request(&json!([57, [1, 0, [], [[10, 0], [48, 0]]], [[0]], ask])),
        Err((26, 1))
    );
    assert_eq!(
        a.request(&json!([57, [1, 1, [], [[10, 0], [48, 0]]], [[0]], ask])),
        Err((26, 0))
    );
    assert_eq!(
        a.request(&json!([57, [], [[1]]])).unwrap(),
        json!([57, [[0, 0, null, []]]])
    );
    assert_eq!(a.request(&json!([57, job, rows, ask])).unwrap(), reply);
}

#[test]
fn cancelled_and_pending_claims_are_distinct_at_full_capacity() {
    let mut book = Book::<64, true>::default();
    let accept = |book: &mut Book<64, true>, e| assert_eq!(book.apply(e).unwrap()[0], 1);
    accept(&mut book, [2, 65535, 0, 200000]);
    for id in (2..=65535).rev() {
        accept(&mut book, [5, 65535, id, 2]);
    }
    accept(&mut book, [6, 65535, 2, 0]);
    let view = book.holdings();
    assert_eq!(view.page(65534, 0).0.len(), 0);
    let mut expected: Vec<_> = (3u32..=65535).collect();
    expected.sort_by_cached_key(|id| id.to_string());
    let mut from = 0;
    for chunk in expected.chunks(50) {
        let (items, next) = view.page(65535, from);
        assert!(items.eq(chunk.iter().map(|&id| [id, 0, 2])));
        assert_eq!(next.is_some(), chunk.len() == 50);
        from = next.unwrap_or(0);
    }
    assert_eq!(from, 0);
    assert_eq!(book.len(), 65536);
}
