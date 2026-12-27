use super::corpus::make;
use serde_json::json;
use std::collections::BTreeSet;
use wtn_zyme::book::{Book, Event, post};

type Streams = [Vec<u8>; 3];

#[derive(Debug, PartialEq, Eq)]
struct Evidence {
    audit: [u64; 8],
    rows: usize,
    distinct: usize,
    repeated: usize,
    absent: usize,
}

fn batch(i: u64, salt: u16) -> [Event; 6] {
    let (a, b, grant, offer, pay, withdraw) = match salt {
        0 => (i % 64, (i + 1) % 64, 3, 50, 21, 10),
        97 => (
            (32 + 3 * i) % 64,
            (39 + 3 * i) % 64,
            1 + (6 + 8 * i) % 31,
            50 + (15 + 30 * i) % 41,
            18 + (19 * i) % 25,
            10 + (12 + 7 * i) % 17,
        ),
        _ => unreachable!(),
    };
    [
        [2, a, 0, 100],
        [3, a, 0, grant],
        [5, a, i, offer],
        [6, a, i, 0],
        [7, a, b, pay],
        [4, a, 0, withdraw],
    ]
}

fn verify(
    rounds: usize,
    salt: u16,
    [add, queries, replies]: &Streams,
) -> Result<Evidence, &'static str> {
    let mut book = Book::<64>::default();
    let mut input = add.split_inclusive(|&b| b == b'\n');
    let mut line = String::new();
    let mut order = Vec::with_capacity(rounds * 6);
    for i in 0..rounds {
        let events = batch(i as u64, salt);
        let a = events[0][1] as u16;
        let b = events[4][2] as u16;
        for event in events {
            line.clear();
            post::statement(&mut line, event).ok_or("statement")?;
            line.push('\n');
            if input.next() != Some(line.as_bytes()) {
                return Err("event");
            }
            let receipt = book.apply(event).map_err(|_| "limit")?;
            if receipt[0] != 1 {
                return Err("rejected");
            }
            if event[0] == 5 && (receipt[3] != 1 || receipt[4] + receipt[5] != event[3]) {
                return Err("escrow");
            }
        }
        let claim = book.observe([1, a.into(), i as u64, 0]);
        if claim[0] != 1 || claim[3..6] != [2, 0, 0] || book.audit(1)[3] != 0 {
            return Err("cancellation");
        }
        let third = if i.is_multiple_of(17) {
            u16::MAX
        } else {
            (b + 32) % 64
        };
        order.extend([a, b, third, a ^ 26, a, b]);
    }
    if input.next().is_some() || book.len() != rounds * 6 {
        return Err("event_count");
    }
    let audit = book.audit(1);
    let people: u64 = (0..64).flat_map(|who| book.balance(who)).sum();
    if people != audit[2] || book.balance(u16::MAX) != [0, 0] {
        return Err("quantity");
    }

    let mut asks = queries.split_inclusive(|&b| b == b'\n');
    let mut answers = replies.split_inclusive(|&b| b == b'\n');
    let mut seen = BTreeSet::new();
    let mut repeated = 0;
    let mut absent = 0;
    for who in order {
        if asks.next() != Some(format!("balance a{who}\n").as_bytes()) {
            return Err("order");
        }
        repeated += usize::from(!seen.insert(who));
        absent += usize::from(who == u16::MAX);
        let [free, earned] = book.balance(who);
        let expected = json!({
            "can_withdraw": (free != 0).then_some(earned),
            "has": free + earned,
            "held": [],
            "today": 0,
            "who": format!("a{who}")
        });
        let mut bytes = serde_json::to_vec(&expected).map_err(|_| "json")?;
        bytes.push(b'\n');
        if answers.next() != Some(bytes.as_slice()) {
            return Err("answer");
        }
    }
    if asks.next().is_some() || answers.next().is_some() {
        return Err("trailing");
    }
    Ok(Evidence {
        audit,
        rows: book.len(),
        distinct: seen.len(),
        repeated,
        absent,
    })
}

#[test]
fn training_and_holdout_match_public_book() {
    for (rounds, salt, expected) in [
        (
            512,
            0,
            Evidence {
                audit: [1, 52736, 46592, 0, 1024, 0, 5120, 1],
                rows: 3072,
                distinct: 65,
                repeated: 3007,
                absent: 31,
            },
        ),
        (
            683,
            97,
            Evidence {
                audit: [1, 79219, 65589, 0, 1337, 0, 12293, 1],
                rows: 4098,
                distinct: 65,
                repeated: 4033,
                absent: 41,
            },
        ),
    ] {
        let streams = make(rounds, salt).unwrap();
        assert_eq!(
            verify(rounds, salt, &streams),
            Ok(expected),
            "{rounds} {salt}"
        );
    }
}

#[test]
fn changed_answer_query_order_and_refunded_offer_are_rejected() {
    let mut streams = make(512, 0).unwrap();
    let check = |streams: &Streams| verify(512, 0, streams);
    let field = br#""has":"#;
    let at = streams[2]
        .windows(field.len())
        .position(|s| s == field)
        .unwrap()
        + field.len();
    let first = streams[2][at];
    streams[2][at] = if first == b'1' { b'2' } else { b'1' };
    assert_eq!(check(&streams), Err("answer"));
    streams[2][at] = first;

    let pair = b"balance a0\nbalance a1\n";
    assert!(streams[1].starts_with(pair));
    streams[1][..pair.len()].rotate_left(pair.len() / 2);
    assert_eq!(check(&streams), Err("order"));
    streams[1][..pair.len()].rotate_right(pair.len() / 2);

    let offer = b"offer c0 a0 50";
    let at = streams[0]
        .windows(offer.len())
        .position(|s| s == offer)
        .unwrap();
    streams[0][at + offer.len() - 1] = b'1';
    assert_eq!(check(&streams), Err("event"));
}
