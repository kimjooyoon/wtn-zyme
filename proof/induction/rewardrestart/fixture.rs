use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::fmt::Write;

pub(super) const NAMES: [&str; 2] = ["market.needs", "market.deals"];
pub(super) const SPEC: &[u8] = include_bytes!("../../../ecosystem/equivalence/order/received.json");
pub(super) type Seed = [Vec<u8>; 2];
pub(super) type Words = [u64; 4];

pub(super) fn digest(x: &[u8]) -> [u8; 32] {
    Sha256::digest(x).into()
}

pub(super) fn docs(k: usize) -> Seed {
    let head = "complaint ocr1 by mina \"Read Tax\"\n";
    let question = match k {
        3 | 7 => format!("{head}retract ocr1 by mina\n"),
        4 => head.replace("mina", "lee"),
        5 => String::new(),
        _ => head.to_string(),
    };
    let key = format!("demand-{}", hex::encode(digest(b"read tax")));
    let mut ledger = String::from("deposit pool 1000\n");
    match k {
        1 | 4 | 5 | 7 => writeln!(ledger, "pay pool mina 100 {key}").unwrap(),
        2 => writeln!(ledger, "pay pool lee 100 {key}").unwrap(),
        6 => writeln!(ledger, "offer {key} pool 20").unwrap(),
        _ => (),
    }
    [question.into_bytes(), ledger.into_bytes()]
}

pub(super) fn expected(k: usize) -> Words {
    match k {
        0 => [2, 0, 0, 0],
        1 | 7 => [6, 100, 5, 95],
        2 => [5, 0, 0, 0],
        3 => [3, 0, 0, 0],
        4 => [1, 0, 0, 0],
        5 => [0, 0, 0, 0],
        6 => [4, 0, 0, 0],
        _ => unreachable!(),
    }
}

pub(super) fn decode(result: &Value) -> Words {
    let spec: Value = serde_json::from_slice(SPEC).unwrap();
    let mut words = [0; 4];
    if result["isError"] == true {
        assert!(result.get("structuredContent").is_none());
        let text = result["content"][0]["text"].as_str().unwrap();
        words[0] = spec["errors"]
            .as_array()
            .unwrap()
            .iter()
            .position(|v| v == &json!(text.as_bytes()))
            .unwrap() as u64;
    } else {
        let data = &result["structuredContent"];
        assert_eq!(data["author"], "mina");
        assert_eq!(data["scope"], "text");
        assert_eq!(
            data["receipt"],
            format!("demand-{}", hex::encode(digest(b"read tax")))
        );
        words[0] = spec["status"]
            .as_array()
            .unwrap()
            .iter()
            .position(|s| s == &data["status"])
            .unwrap() as u64;
        if words[0] == 6 {
            assert_eq!(data["sponsor"], "pool");
            words[1..].copy_from_slice(&["gross", "fee", "net"].map(|k| data[k].as_u64().unwrap()));
        } else {
            for k in ["gross", "fee", "net", "sponsor"] {
                assert!(data.get(k).is_none())
            }
        }
    }
    words
}
