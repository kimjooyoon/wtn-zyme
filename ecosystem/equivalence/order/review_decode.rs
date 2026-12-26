use serde::Deserialize;
use serde_json::{Value, json};
use std::{io::Cursor, sync::OnceLock};
use wtn_zyme::{Agent, Fault};

pub const LIMIT: usize = 1 << 24;
pub const SPEC: &[u8] = include_bytes!("review.json");
const MAX: usize = 65536;
const QUERIES: [&str; 10] = [
    "audit", "balance", "claim", "offers", "usage", "fund", "read", "rules", "settled", "funds",
];

type Templates = Vec<(u8, u8, Vec<u8>, Value, [u8; 32])>;
type Step = (u8, Vec<u64>, Vec<Vec<u8>>);
type Frame = (u8, u8, Vec<u8>, Vec<u8>, Vec<u8>, Vec<Step>);
type R<T> = Result<T, Fault>;

pub enum Call {
    Deal(String),
    Note(String),
    Read(&'static str, String),
    Lookup(&'static str, String),
    Dispute(String, String, String, String),
    Why(String),
}

pub struct Batch {
    pub pins: [String; 2],
    pub calls: Vec<(u64, Call)>,
}

fn event(agent: &mut Agent, op: u8, values: &[u64], words: Vec<Vec<u8>>) -> R<String> {
    static SET: OnceLock<Templates> = OnceLock::new();
    let bank = SET.get_or_init(|| {
        let spec: Value = serde_json::from_str(include_str!("../delivery.json")).unwrap();
        serde_json::from_value(spec["templates"].clone()).unwrap()
    });
    let (_, _, fields, src, pin) = bank
        .iter()
        .find(|(id, variant, _, _, _)| *id == op && values == [u64::from(*variant)])
        .ok_or((26, 0))?;
    if words.len() != fields.len() || fields.contains(&0) {
        return Err((26, 0));
    }
    let mut out = agent.request(&json!([46, lines::to_hex(pin), src, words]))?;
    let row: Vec<u8> = serde_json::from_value(out[1].take()).map_err(|_| (27, 0))?;
    let mut text = String::from_utf8(row).map_err(|_| (27, 0))?;
    if text.pop() != Some('\n')
        || text.contains(['\n', '\r'])
        || out[2].as_array().map(Vec::len) != Some(1)
    {
        return Err((27, 0));
    }
    Ok(text)
}

fn parse(agent: &mut Agent, op: u8, nums: Vec<u64>, mut words: Vec<Vec<u8>>) -> R<Call> {
    if matches!(op, 5 | 6 | 12..=18) {
        return event(agent, op, &nums, words).map(Call::Deal);
    }
    if !nums.is_empty() || words.len() > 256 {
        return Err((26, 0));
    }
    let content = if matches!(op, 71 | 73..=75) {
        let s = String::from_utf8(words.pop().ok_or((26, 0))?).map_err(|_| (27, 0))?;
        if s.len() > 4096 || s.chars().any(char::is_control) {
            return Err((27, 0));
        }
        s
    } else {
        String::new()
    };
    let names = words
        .into_iter()
        .map(|bytes| {
            let name = String::from_utf8(bytes).map_err(|_| (27, 0))?;
            if name.is_empty() || lines::events::name(&name, 500).is_err() {
                return Err((27, 0));
            }
            Ok(name)
        })
        .collect::<R<Vec<String>>>()?;
    Ok(match (op, names.as_slice()) {
        (32..=41, fields) => {
            let valid = match op {
                32 => fields.is_empty(),
                33 | 37 => (1..=2).contains(&fields.len()),
                34 | 36 | 38 | 39 => fields.len() == 1,
                35 => fields.len() <= 2,
                40 => fields.len() <= 64,
                41 => fields.len() <= 1,
                _ => false,
            };
            if !valid {
                return Err((26, 0));
            }
            Call::Read(QUERIES[usize::from(op - 32)], fields.join(" "))
        }
        (68, [id, who]) => Call::Note(format!("retract {id} by {who}")),
        (69, [_, ..]) => Call::Lookup("find", names.join(" ")),
        (70, []) => Call::Lookup("gaps", String::new()),
        (71, [id, who]) => {
            let line = event(
                agent,
                13,
                &[0],
                vec![id.as_bytes().into(), who.as_bytes().into()],
            )?;
            Call::Dispute(line, id.clone(), who.clone(), content)
        }
        (72, [id]) => Call::Why(id.clone()),
        (73 | 75, [id, who, src @ ..]) => {
            let line = context(id, who, src, &content);
            if op == 75 {
                Call::Lookup("diff", line)
            } else {
                Call::Note(line)
            }
        }
        (74, [id, who, product]) => Call::Note(format!(
            "complaint {id} by {who} about {product} \"{content}\""
        )),
        _ => return Err((26, 0)),
    })
}

pub fn context(id: &str, who: &str, sources: &[String], content: &str) -> String {
    let from = if sources.is_empty() {
        String::new()
    } else {
        format!(" from {}", sources.join(" "))
    };
    format!("context {id} by {who}{from} \"{content}\"")
}

pub fn batch(input: &[u8], agent: &mut Agent) -> R<Batch> {
    let (header, body) = input.split_first_chunk::<4>().ok_or((27, 0))?;
    if u32::from_le_bytes(*header) as usize != body.len() {
        return Err((27, 0));
    }
    let mut de = rmp_serde::Deserializer::new(Cursor::new(body));
    let (action, version, pin, needs, deals, steps): Frame =
        Deserialize::deserialize(&mut de).map_err(|_| (27, 0))?;
    if de.position() != body.len() as u64
        || action != 3
        || version != 5
        || lines::to_hex(&pin) != deals::hash(SPEC)
        || needs.len() != 32
        || deals.len() != 32
    {
        return Err((31, 0));
    }
    if !(1..=MAX).contains(&steps.len()) {
        return Err((4, 0));
    }
    let mut calls = Vec::with_capacity(steps.len());
    let mut room = LIMIT;
    for (i, (tag, n, w)) in steps.into_iter().enumerate() {
        let call = parse(agent, tag & 127, n, w).map_err(|(e, _)| (e, i))?;
        let size = match &call {
            Call::Note(s)
            | Call::Deal(s)
            | Call::Read(_, s)
            | Call::Lookup(_, s)
            | Call::Why(s) => s.len(),
            Call::Dispute(line, id, who, s) => line.len() + 2 * id.len() + who.len() + s.len() + 64,
        };
        room = room.checked_sub(size + 1).ok_or((4, i))?;
        calls.push((u64::from(tag >> 7), call))
    }
    Ok(Batch {
        pins: [lines::to_hex(&needs), lines::to_hex(&deals)],
        calls,
    })
}
