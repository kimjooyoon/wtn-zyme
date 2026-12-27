use serde_json::{Value, json};
use std::io::{self, Write};

const CALLS: usize = 8192;
const ROWS: usize = 32768;
const LINE: usize = 1 << 20;
const TOTAL: usize = 8 << 20;

struct Frame<'a> {
    bytes: &'a mut Vec<u8>,
    end: usize,
}

impl Write for Frame<'_> {
    fn write(&mut self, src: &[u8]) -> io::Result<usize> {
        if src.len() > self.end - self.bytes.len() {
            return Err(io::Error::other("receipts_size"));
        }
        self.bytes.extend_from_slice(src);
        Ok(src.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

fn digest(value: &Value) -> bool {
    value.as_str().is_some_and(|s| {
        s.len() == 64
            && s.bytes()
                .all(|b| b.is_ascii_digit() || matches!(b, b'a'..=b'f'))
    })
}

fn valid(args: &Value) -> bool {
    let p = &args["purchase"];
    if args.as_object().is_none_or(|fields| fields.len() != 2)
        || !p["free"].is_u64()
        || !digest(&p["quote_id"])
    {
        return false;
    }
    match (p["v"].as_u64(), p.as_object().map(|fields| fields.len())) {
        (Some(1), Some(4)) => {}
        (Some(2), Some(5)) if digest(&p["approval"]) => {}
        _ => return false,
    }
    let mut remaining = LINE;
    for (rows, ids) in [(&args["ids"], true), (&p["offers"], false)] {
        let Some(rows) = rows.as_array().filter(|v| (1..=ROWS).contains(&v.len())) else {
            return false;
        };
        for row in rows {
            let Some(s) = row
                .as_str()
                .filter(|s| !s.is_empty() && s.len() <= remaining)
            else {
                return false;
            };
            remaining -= s.len();
            if ids {
                if s.chars()
                    .any(|c| c.is_whitespace() || c.is_control() || matches!(c, '#' | '"'))
                {
                    return false;
                }
            } else if s.contains(['\n', '\r']) {
                return false;
            }
        }
    }
    true
}

pub(super) fn start() -> crate::Result<Vec<u8>> {
    let mut bytes = Vec::new();
    for message in [
        json!({"jsonrpc":"2.0","id":0,"method":"initialize","params":{
            "protocolVersion":"2025-11-25","capabilities":{},"clientInfo":{"name":"zyme","version":"1"}
        }}),
        json!({"jsonrpc":"2.0","method":"notifications/initialized"}),
    ] {
        serde_json::to_writer(&mut bytes, &message)?;
        bytes.push(b'\n');
    }
    Ok(bytes)
}

pub(super) fn frames(entries: &[(usize, &Value)]) -> crate::Result<Vec<u8>> {
    if !(1..=CALLS).contains(&entries.len()) {
        return Err("receipts_count".into());
    }
    let mut bytes = start()?;
    let mut previous = 0;
    for &(ordinal, args) in entries {
        let id = ordinal
            .checked_add(1)
            .filter(|&id| id > previous)
            .ok_or("receipts_order")?;
        if !valid(args) {
            return Err("receipts_arguments".into());
        }
        let end = (bytes.len() + LINE).min(TOTAL);
        let mut frame = Frame {
            bytes: &mut bytes,
            end,
        };
        write!(
            frame,
            r#"{{"id":{id},"jsonrpc":"2.0","method":"tools/call","params":{{"arguments":"#
        )?;
        serde_json::to_writer(&mut frame, args)?;
        frame.write_all(b",\"name\":\"receipts\"}}\n")?;
        previous = id;
    }
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Value {
        json!({"ids":["n.x"],"purchase":{"v":1,"free":0,"quote_id":"a".repeat(64),"offers":["offer n.x p 5 m"]}})
    }

    #[test]
    fn only_receipts_follow_initialization_with_original_ordinals() {
        let a = sample();
        let mut b = sample();
        b["purchase"]["v"] = json!(2);
        b["purchase"]["approval"] = json!("b".repeat(64));
        b["purchase"]["offers"] = json!([
            r#"# text \"}\n{\"method\":\"tools/call\"}"#,
            "offer n.x p 5 m"
        ]);
        let bytes = frames(&[(0, &a), (7, &b)]).unwrap();
        let rows: Vec<Value> = bytes
            .strip_suffix(b"\n")
            .unwrap()
            .split(|&b| b == b'\n')
            .map(|line| serde_json::from_slice(line).unwrap())
            .collect();
        assert_eq!(rows.len(), 4);
        assert_eq!(
            rows[0],
            json!({"jsonrpc":"2.0","method":"initialize","id":0,"params":{
                "protocolVersion":"2025-11-25","capabilities":{},"clientInfo":{"name":"zyme","version":"1"}
            }})
        );
        assert_eq!(
            rows[1],
            json!({"jsonrpc":"2.0","method":"notifications/initialized"})
        );
        for (row, id, args) in [(&rows[2], 1, a), (&rows[3], 8, b)] {
            assert_eq!(
                *row,
                json!({"id":id,"jsonrpc":"2.0","method":"tools/call",
                "params":{"name":"receipts","arguments":args}})
            );
        }
    }

    #[test]
    fn no_invocation_or_host_overrides() {
        for key in [
            "method",
            "name",
            "actor",
            "buyer",
            "role",
            "sponsor",
            "_meta",
            "arguments",
            "revision",
            "retain",
            "commit",
        ] {
            for path in ["", "/purchase"] {
                let mut bad = sample();
                bad.pointer_mut(path).unwrap()[key] = json!("buy");
                assert!(frames(&[(0, &bad)]).is_err());
            }
        }
        for ids in [
            json!([]),
            json!("n.x"),
            json!([""]),
            json!(["a b"]),
            json!(["a#b"]),
            json!(["a\"b"]),
            json!(["x\u{2003}y"]),
            json!(["x\u{7f}"]),
            json!([{"id":"n.x"}]),
        ] {
            let mut bad = sample();
            bad["ids"] = ids;
            assert!(frames(&[(0, &bad)]).is_err());
        }
    }

    #[test]
    fn reject_malformed_purchase_and_frame_injection() {
        let a = sample();
        for (key, value) in [
            ("offers", json!([])),
            ("offers", json!([null])),
            ("offers", json!([""])),
            (
                "offers",
                json!(["offer n.x p 5 m\n{\"method\":\"tools/call\"}"]),
            ),
            ("offers", json!(["offer n.x p 5 m\r"])),
            ("free", json!(-1)),
            ("free", json!(1.0)),
            ("v", json!(2)),
            ("v", json!("1")),
            ("v", json!(3)),
            ("approval", json!("b".repeat(64))),
            ("quote_id", json!("A".repeat(64))),
            ("quote_id", json!("f".repeat(63))),
        ] {
            let mut bad = sample();
            bad["purchase"][key] = value;
            assert!(frames(&[(0, &a), (1, &bad)]).is_err());
        }
        let mut bad = sample();
        bad["purchase"]["v"] = json!(2);
        bad["purchase"]["approval"] = json!("g".repeat(64));
        assert!(frames(&[(0, &bad)]).is_err());
    }

    #[test]
    fn exact_call_count_and_monotone_ids() {
        let a = sample();
        assert!(frames(&[]).is_err());
        assert!(frames(&[(usize::MAX, &a)]).is_err());
        assert!(frames(&[(1, &a), (1, &a)]).is_err());
        assert!(frames(&[(2, &a), (1, &a)]).is_err());
        let entries: Vec<_> = (0..=CALLS).map(|i| (i, &a)).collect();
        assert!(frames(&entries).is_err());
        let bytes = frames(&entries[..CALLS]).unwrap();
        assert_eq!(bytes.iter().filter(|&&b| b == b'\n').count(), CALLS + 2);
    }

    #[test]
    fn accepted_arrays_are_bounded_without_rewriting_semantic_controls() {
        let mut a = sample();
        a["ids"] = json!(vec!["n.x"; ROWS]);
        a["purchase"]["offers"] = json!(vec!["#"; ROWS]);
        assert!(frames(&[(0, &a)]).is_ok());
        a["ids"].as_array_mut().unwrap().push(json!("n.x"));
        assert!(frames(&[(0, &a)]).is_err());
        a["ids"] = json!(["n.x"]);
        a["purchase"]["offers"]
            .as_array_mut()
            .unwrap()
            .push(json!("#"));
        assert!(frames(&[(0, &a)]).is_err());
    }

    fn sized(size: usize) -> Value {
        let mut a = sample();
        a["purchase"]["offers"][0] = json!("#");
        let bytes = frames(&[(0, &a)]).unwrap();
        let line = bytes.split_inclusive(|&b| b == b'\n').next_back().unwrap();
        a["purchase"]["offers"][0] = Value::String("#".repeat(size - line.len() + 1));
        a
    }

    #[test]
    fn frame_and_total_limits_include_all_newlines() {
        let full = sized(LINE);
        let header = frames(&[(0, &full)]).unwrap().len() - LINE;
        assert!(frames(&[(0, &sized(LINE + 1))]).is_err());
        let mut escaped = sized(LINE);
        let mut offer = escaped["purchase"]["offers"][0]
            .as_str()
            .unwrap()
            .to_owned();
        offer.replace_range(1..2, "\"");
        escaped["purchase"]["offers"][0] = Value::String(offer);
        assert!(frames(&[(0, &escaped)]).is_err());
        let last = sized(LINE - header);
        let extra = sized(LINE - header + 1);
        let mut entries: Vec<_> = (0..7).map(|i| (i, &full)).collect();
        entries.push((7, &last));
        assert_eq!(frames(&entries).unwrap().len(), TOTAL);
        entries[7].1 = &extra;
        assert!(frames(&entries).is_err());
    }
}
