use deals::Purse;
use ed25519_dalek::{Signer, SigningKey};
use lines::{Document, Text};
use needs::{Held, Known};
use serde_json::{Value, from_value, json};
use std::io::{self, BufRead};

fn document<D: Document>(text: String) -> D {
    let mut doc = D::new(Text::Memory(text.clone()));
    let mut offset = 0;
    for line in text.lines() {
        doc.add(offset, line).unwrap();
        offset += line.len() as u64 + 1;
    }
    doc
}

fn split([free, earned]: [u64; 2]) -> Value {
    let p = Purse { free, earned };
    let (fee, rest) = p.split_fee();
    json!([
        deals::fee(p.sum()),
        deals::bond(p.sum()),
        fee.free,
        fee.earned,
        rest.free,
        rest.earned,
        deals::counted(p)
    ])
}

fn price([x, y, both, floor, held, budget, has_x, has_y]: [u64; 8]) -> Value {
    let text = format!(
        "product x1 by s gives x cost={x}\nproduct y1 by t gives y cost={y}\nproduct xy by u gives x y cost={both}\nneed n by p wants x y\nneed b by p wants x y cost<={budget}\n"
    );
    let doc: needs::Document = document(text);
    let mut held = Held {
        cost: held,
        ..Held::default()
    };
    for (item, flag) in [("x", has_x), ("y", has_y)] {
        if flag == 1 {
            held.gives.push(item.into());
        }
    }
    let plan = |need: &str| {
        needs::priced_offers(
            &doc,
            need,
            &held,
            &Known::default(),
            |_| true,
            |_, _| None,
            u32::try_from(floor).unwrap(),
        )
    };
    let total = |p: needs::PricedOffers| {
        p.lines
            .iter()
            .filter_map(|s| s.strip_prefix("offer "))
            .map(|s| s.split_whitespace().nth(2).unwrap().parse::<u64>().unwrap())
            .sum::<u64>()
    };
    let cost = total(plan("n").unwrap());
    let limited = plan("b").map(total);
    if let Ok(actual) = limited {
        assert_eq!(cost, actual);
    }
    json!([cost, u8::from(limited.is_ok())])
}

fn attempts((program, contents): (Vec<u8>, Vec<Vec<u8>>)) -> Value {
    let proof = deals::hash(&program);
    let text = format!(
        "deposit p 100\ncheck {}\noffer q p 10 check-{proof}\n",
        lines::to_hex(&program)
    );
    let ledger: deals::Ledger = document(text);
    let answers: Vec<_> = contents
        .iter()
        .map(|bytes| u8::from(ledger.attempt("q", &lines::to_hex(bytes)).unwrap()))
        .collect();
    json!(answers)
}

fn oracle(v: Value) -> Value {
    let (op, arg): (u8, Value) = from_value(v).unwrap();
    match op {
        0 => split(from_value(arg).unwrap()),
        1 => price(from_value(arg).unwrap()),
        2 => {
            let (s, limit): (String, usize) = from_value(arg).unwrap();
            json!([u8::from(lines::events::name(&s, limit).is_ok())])
        }
        5 => {
            let (seed, payload): ([u8; 32], String) = from_value(arg).unwrap();
            let key = SigningKey::from_bytes(&seed);
            json!([
                lines::to_hex(key.verifying_key().as_bytes()),
                lines::to_hex(&key.sign(payload.as_bytes()).to_bytes())
            ])
        }
        26 => attempts(from_value(arg).unwrap()),
        _ => unreachable!(),
    }
}

fn main() {
    for line in io::stdin().lock().lines() {
        let v = serde_json::from_str(&line.unwrap()).unwrap();
        println!("{}", oracle(v));
    }
}
