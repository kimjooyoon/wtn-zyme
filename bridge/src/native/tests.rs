use super::*;
use serde_json::json;
use wtn_zyme::book::Book;

fn scope(mask: u64) -> Scope {
    let args = [
        mask,
        0,
        65535,
        0,
        65535,
        0,
        65535,
        1 << 56,
        4000000000,
        65536,
    ]
    .map(|n| n.to_string());
    Scope::parse("3", &args).unwrap()
}

fn request(events: Vec<Event>) -> Request {
    Request {
        mode: 1,
        expected: Some([0; 32]),
        extended: false,
        events,
    }
}

#[test]
fn permissions() {
    let events = [
        [0, 0, 0, 0],
        [1, 0, 1, 0],
        [2, 0, 0, 1],
        [3, 0, 0, 1],
        [4, 0, 0, 1],
        [5, 0, 1, 2],
        [6, 0, 1, 0],
        [7, 0, 1, 2],
        [8, 0, 1, 8],
    ];
    for mask in 0..512 {
        let scope = scope(mask);
        for event in events {
            let mut req = request(vec![event]);
            req.extended = true;
            for mode in [0, 1, 3] {
                req.mode = mode;
                let ok = mask & (1 << event[0]) != 0 && (mode != 0 || event[0] < 2);
                assert_eq!(scope.authorize(&req).is_ok(), ok);
            }
        }
    }
}

#[test]
fn model() {
    let mut events = vec![[2, 1, 0, 1000000000], [3, 65535, 0, 1000000000]];
    for op in 0..=9 {
        for who in [0, 1, 65535, 65536, u64::MAX] {
            for arg in [0, 1, 65535, 65536, u64::MAX] {
                for n in [0, 1, 2, 19, 20, 21, 1000000000, 1000000001, u64::MAX] {
                    events.push([op, who, arg, n]);
                }
            }
        }
    }
    let mut book = Book::<64>::default();
    let mut ledger = Ledger::default();
    let req = request(events);
    let result = Batch::stage(&mut ledger, &req, &scope(255), 0).unwrap();
    let mut count = 0;
    let mut sum = 0;
    for (i, &evt) in req.events.iter().enumerate() {
        let expected = book.apply(evt).unwrap();
        assert_eq!(result.preview[i], expected, "{evt:?}");
        if evt[0] > 1 && expected[0] > 0 {
            sum += evt[3];
            count += 1;
        } else {
            assert!(result.parts[i].is_empty());
        }
    }
    assert_eq!((result.debit, result.count), (sum, count));
}

#[test]
fn kernels() {
    let good = [10, 0, 48, 10, 1, 48, 10, 2, 48, 10, 3, 48];
    let rows = [[2, 0, 0, 1], [7, 0, 1, 2]];
    let req = Request::parse(json!([3, vec![0u8; 32], good, rows])).unwrap();
    assert_eq!(req.events, rows);
    let boolean = [10, 0, 48, 10, 1, 48, 10, 2, 48, 10, 3, 10, 2, 40, 54];
    let input = [10, 0, 48, 10, 1, 48, 10, 2, 48, 2, 2, 97, 48, 16, 48];
    for code in [boolean.as_slice(), input.as_slice()] {
        let r = Request::parse(json!([0, code, rows]));
        assert!(matches!(r, Err((26, _))));
    }
}

#[test]
fn overflow() {
    let code = [10, 0, 48, 10, 1, 48, 10, 2, 48, 10, 3, 10, 4, 32, 48];
    let triple = [2u64, 0, 0, 1, 0];
    let mut input = vec![triple; 130];
    input[99][4] = u64::MAX;
    let r = Request::parse(json!([0, code, input]));
    assert!(matches!(r, Err((7, _))));
}
