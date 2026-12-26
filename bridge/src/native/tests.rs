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
            assert!(result.lengths[i] == 0);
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

#[test]
fn mixed_audit() {
    let mut book = Book::<0>::default();
    let mut ledger = Ledger::default();
    let audit = deals::TOOL
        .questions
        .iter()
        .find(|q| q.name == "audit")
        .unwrap()
        .answer;
    let mut offset = 0;
    for i in 0..512 {
        let a = i % 23;
        let b = (i + 1) % 23;
        for e in [
            [2, a, 0, 240],
            [3, a, 0, 20],
            [5, a, i, 76],
            [1, b, i, 0],
            [7, a, b, 34],
            [6, b, i, 0],
            [4, a, 0, 2500],
            [6, a, i, 0],
            [0, a, 0, 0],
        ] {
            let r = book.apply(e).unwrap();
            let mut cmd = String::new();
            let ok = if e[0] < 2 {
                true
            } else if line(&mut cmd, &ledger, e).is_some() && ledger.add(offset, &cmd).is_ok() {
                offset += cmd.len() as u64 + 1;
                true
            } else {
                false
            };
            assert_eq!(r[0], u64::from(ok));
            let answer = audit(&ledger, "").unwrap();
            let places = &answer["places"];
            assert_eq!(
                json!(book.audit(r[0])),
                json!([
                    r[0],
                    answer["issued"],
                    places["people"],
                    places["held"],
                    places["fees"],
                    places["expired"],
                    places["withdrawn"],
                    u64::from(answer["adds_up"].as_bool().unwrap())
                ])
            );
        }
    }
}

#[test]
fn projected_history() {
    use lines::Text;
    use projection::{Projection, decode};
    for line in [
        "",
        "season",
        "deposit a000 1",
        "grant a1 0",
        "deposit a65536 1",
        "pay a1 a1 2",
        "cancel c01 a1",
        "offer c1 a3 2 x",
        "deposit  a1 2",
        "deposit a0 1000000001",
        "deposit a0 +1",
        "pay a1 a2 3 ",
    ] {
        assert!(decode(line).is_none(), "{line}");
    }
    let mut doc = Ledger::default();
    let mut projection = Projection::new(Text::Memory(String::new()));
    let mut offset = 0;
    for i in 0..512u64 {
        let a = i * 40503 % 65536;
        let b = 65535 - a;
        let c = i * 5391 % 65536;
        for cmd in [
            format!("deposit a{a} 100"),
            format!("grant a{a} 20"),
            format!("offer c{c} a{a} 40"),
            format!("cancel c{c} a{b}"),
            format!("withdraw a{a} 100"),
            format!("pay a{a} a{b} 50"),
            format!("cancel c{c} a{a}"),
            format!("cancel c{c} a{a}"),
            format!("withdraw a{b} 20"),
        ] {
            let ok = projection.check(&cmd).is_ok();
            let expected = doc.add(offset, &cmd).is_ok();
            assert_eq!(expected, ok, "{cmd}");
            assert_eq!(expected, projection.add(offset, &cmd).is_ok());
            if ok {
                offset += cmd.len() as u64 + 1
            }
            for id in [a, b] {
                let p = purse(&doc, id);
                assert_eq!(projection.book.balance(id as u16), [p.free, p.earned]);
                for e in [
                    [0, id, 0, 0],
                    [1, id, c, 0],
                    [1, id, c, 1],
                    [0, id, 65536, 0],
                ] {
                    assert_eq!(projection.book.observe(e), row(&doc, e, false));
                }
            }
        }
    }
}

#[test]
fn saturated_snapshot() {
    use wtn_zyme::book::MAX_EVENTS;
    let mut book = Book::<64, true>::default();
    for _ in 0..MAX_EVENTS {
        assert_eq!(book.apply([2, 65535, 0, 1_000_000_000]).unwrap()[0], 1);
    }
    let expected = [1, 0, 65_536_000_000_000, 0, 0, 0, 0, 0, 0, 0, 0];
    for op in [0, 1] {
        assert_eq!(book.observe([op, 65535, 0, 0]), expected);
        assert_eq!(book.observe([op, 65535, 0, 1]), [0; 11]);
    }
    assert_eq!(book.observe([3, 65535, 0, 1]), [0; 11]);
    assert_eq!(book.len(), MAX_EVENTS);
    assert!(book.apply([3, 65535, 0, 1]).is_err());
    assert_eq!(book.observe([0, 65535, 0, 0]), expected);
}
