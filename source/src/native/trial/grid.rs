use crate::{Result, Value, json};
use std::io::Cursor;

use super::PROTOCOLS;
const LEXICAL: [&str; 4] = ["2.0", "2e0", "0.0", "0e0"];
const REQUESTS: usize = 510;
const FRAME: usize = wtn_zyme::Agent::TRIAL_FRAME_BYTES[0];
const MAX_BYTES: usize = 1 << 18;

fn call(id: &str, args: Value) -> Value {
    json!({"jsonrpc":"2.0","id":id,"method":"tools/call","params":{"name":"zyme_trial","arguments":args}})
}

fn negative() -> Vec<Value> {
    let mut rows = vec![
        json!({}),
        json!({"op":"other"}),
        json!({"op":"Trial"}),
        json!({"op":"trial","extra":true}),
    ];
    for reference in [
        Value::Null,
        json!(0),
        json!(-1),
        json!(4294967296_u64),
        json!("2"),
        json!(true),
        json!(1.5),
    ] {
        rows.push(json!({"op":"next","ref":reference}));
    }
    for verdict in [json!("other"), json!(1)] {
        rows.push(json!({"op":"feedback","ref":2,"verdict":verdict,"capability":0}));
    }
    for cap in [Value::Null, json!(true), json!("0"), json!(1)] {
        rows.push(json!({"op":"feedback","ref":2,"verdict":"blocked","capability":cap}));
    }
    rows
}

fn lexical(token: &str) -> Result<Value> {
    let args = match token {
        "2.0" | "2e0" => json!({"op":"next","ref":2.0}),
        "0.0" | "0e0" => json!({"op":"feedback","ref":2,"verdict":"blocked","capability":0.0}),
        _ => return Err("trial_lexeme".into()),
    };
    Ok(call(&format!("lex/{token}"), args))
}

pub(super) fn requests(protocol: &str) -> Result<Vec<Value>> {
    if !PROTOCOLS.contains(&protocol) {
        return Err("trial_protocol".into());
    }
    let cfg: Value = serde_json::from_str(include_str!(
        "../../../../src/agent/context/tasks/catalog.json"
    ))?;
    let verdicts = cfg["verdicts"].as_array().ok_or("trial_verdicts")?;
    let ids = cfg["capabilities"].as_array().ok_or("trial_capabilities")?;
    if verdicts.len() != 3
        || ids.len() != 8
        || !verdicts.iter().all(Value::is_string)
        || !ids.iter().all(|id| id.as_u64().is_some_and(|n| n > 1))
    {
        return Err("trial_catalog".into());
    }
    let mut rows = Vec::with_capacity(REQUESTS);
    rows.push(
        json!({"jsonrpc":"2.0","id":0,"method":"initialize","params":{"protocolVersion":protocol}}),
    );
    rows.push(json!({"jsonrpc":"2.0","method":"notifications/initialized"}));
    rows.push(json!({"jsonrpc":"2.0","id":1,"method":"tools/list","params":{}}));

    let mut bad = Vec::new();
    let mut feedback = Vec::new();
    let zero = json!(0);
    for op in ["trial", "choice", "next", "feedback", "tally"] {
        for reference in [false, true] {
            for verdict in std::iter::once(None).chain(verdicts.iter().map(Some)) {
                for cap in [None, Some(&zero)].into_iter().chain(ids.iter().map(Some)) {
                    let mut args = json!({"op":op});
                    if reference {
                        args["ref"] = json!(2);
                    }
                    if let Some(v) = verdict {
                        args["verdict"] = v.clone();
                    }
                    if let Some(c) = cap {
                        args["capability"] = c.clone();
                    }
                    let exact = match op {
                        "feedback" => reference && verdict.is_some() && cap.is_some(),
                        _ => reference == (op == "next") && verdict.is_none() && cap.is_none(),
                    };
                    if !exact {
                        bad.push(call(&format!("bad/{}", bad.len()), args));
                    } else if op == "feedback" {
                        feedback.push(args);
                    } else {
                        rows.push(call(&format!("ok/{op}"), args));
                    }
                }
            }
        }
    }
    if rows.len() != 7 || bad.len() != 369 || feedback.len() != 27 {
        return Err("trial_grid".into());
    }
    rows.extend(bad);
    for (i, args) in negative().into_iter().enumerate() {
        rows.push(call(&format!("neg/{i}"), args));
    }
    for token in LEXICAL {
        rows.push(lexical(token)?);
    }
    rows.push(call("after", json!({"op":"tally"})));
    rows.push(call("live", json!({"op":"next","ref":2})));
    for (i, mut args) in feedback.into_iter().enumerate() {
        let reference = 7 + 4 * i;
        args["ref"] = json!(reference);
        let next = json!({"op":"next","ref":reference});
        rows.push(call(&format!("choice/{i}"), json!({"op":"choice"})));
        rows.push(call(&format!("next/{i}"), next.clone()));
        rows.push(call(&format!("ok/{i}"), args));
        rows.push(call(&format!("done/{i}"), next));
    }
    rows.push(call("end", json!({"op":"tally"})));
    rows.push(call("stale", json!({"op":"next","ref":u32::MAX})));
    rows.push(call("last", json!({"op":"tally"})));
    if rows.len() != REQUESTS {
        return Err("trial_count".into());
    }
    Ok(rows)
}

fn spell(request: &Value, line: &mut [u8]) -> Result<()> {
    let Some(token) = request["id"]
        .as_str()
        .and_then(|id| id.strip_prefix("lex/"))
    else {
        return Ok(());
    };
    if *request != lexical(token)? {
        return Err("trial_lexical_request".into());
    }
    let field = if token.starts_with('2') {
        b"\"ref\":2.0".as_slice()
    } else {
        b"\"capability\":0.0".as_slice()
    };
    let start = line
        .windows(field.len())
        .position(|part| part == field)
        .ok_or("trial_number")?;
    let end = start + field.len();
    line[end - 3..end].copy_from_slice(token.as_bytes());
    Ok(())
}

pub(super) fn encode(requests: &[Value]) -> Result<Vec<u8>> {
    if !(1..=REQUESTS).contains(&requests.len()) {
        return Err("trial_request_count".into());
    }
    let mut bytes = Vec::with_capacity(requests.len() * 160);
    let mut frame = [0_u8; FRAME];
    for request in requests {
        if !request.is_object() {
            return Err("trial_request".into());
        }
        let mut cursor = Cursor::new(&mut frame[..FRAME - 1]);
        serde_json::to_writer(&mut cursor, request)?;
        let n = cursor.position() as usize;
        if bytes.len() + n + 1 > MAX_BYTES {
            return Err("trial_bytes".into());
        }
        spell(request, &mut frame[..n])?;
        frame[n] = b'\n';
        bytes.extend_from_slice(&frame[..=n]);
    }
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    #[test]
    fn every_protocol_preserves_grid_order_and_feedback_references() {
        for protocol in PROTOCOLS {
            let rows = requests(protocol).unwrap();
            assert_eq!(rows.len(), 510);
            assert_eq!(rows[0]["params"]["protocolVersion"], protocol);
            assert_eq!(rows[0]["id"], 0);
            assert!(rows[1].get("id").is_none());
            assert_eq!(rows[1]["method"], "notifications/initialized");
            assert_eq!(rows[2]["id"], 1);
            assert_eq!(rows[2]["method"], "tools/list");
            let mut seen = BTreeSet::new();
            let mut cases = BTreeSet::new();
            for row in &rows[3..] {
                assert_eq!(row["method"], "tools/call");
                assert_eq!(row["params"]["name"], "zyme_trial");
                let id = row["id"].as_str().unwrap();
                assert!(seen.insert(id));
                if id.starts_with("ok/") || id.starts_with("bad/") {
                    let mut args = row["params"]["arguments"].clone();
                    if args.get("ref").is_some() {
                        args["ref"] = json!(2);
                    }
                    assert!(cases.insert(args.to_string()));
                }
            }
            assert_eq!(cases.len(), 400);
            for (i, op) in ["trial", "choice", "next", "tally"].iter().enumerate() {
                assert_eq!(rows[3 + i]["id"], format!("ok/{op}"));
            }
            for (start, n, label) in [(7_usize, 369_usize, "bad"), (376, 17, "neg")] {
                for i in 0..n {
                    assert_eq!(rows[start + i]["id"], format!("{label}/{i}"));
                }
            }
            assert_eq!(
                rows[7]["params"]["arguments"],
                json!({"op":"trial","capability":0})
            );
            assert_eq!(
                rows[375]["params"]["arguments"],
                json!({"op":"tally","ref":2,"verdict":"useful","capability":527})
            );
            for (i, value) in [
                Value::Null,
                json!(0),
                json!(-1),
                json!(4294967296_u64),
                json!("2"),
                json!(true),
                json!(1.5),
            ]
            .into_iter()
            .enumerate()
            {
                assert_eq!(
                    rows[380 + i]["params"]["arguments"],
                    json!({"op":"next","ref":value})
                );
            }
            assert_eq!(rows[387]["params"]["arguments"]["verdict"], "other");
            assert_eq!(rows[388]["params"]["arguments"]["verdict"], 1);
            for (i, value) in [Value::Null, json!(true), json!("0"), json!(1)]
                .into_iter()
                .enumerate()
            {
                assert_eq!(
                    rows[389 + i]["params"]["arguments"],
                    json!({"op":"feedback","ref":2,"verdict":"blocked","capability":value})
                );
            }
            assert_eq!(rows[397]["id"], "after");
            assert_eq!(rows[398]["id"], "live");
            for i in 0..27 {
                let offset = 399 + i * 4;
                for (j, label) in ["choice", "next", "ok", "done"].iter().enumerate() {
                    let row = &rows[offset + j];
                    assert_eq!(row["id"], format!("{label}/{i}"));
                    if j != 0 {
                        assert_eq!(row["params"]["arguments"]["ref"], 7 + 4 * i);
                    }
                }
                let args = &rows[offset + 2]["params"]["arguments"];
                assert_eq!(args["verdict"], ["blocked", "partial", "useful"][i / 9]);
                assert_eq!(
                    args["capability"],
                    [0, 43, 55, 56, 516, 517, 519, 525, 527][i % 9]
                );
            }
            assert_eq!(rows[507]["id"], "end");
            assert_eq!(rows[508]["params"]["arguments"]["ref"], u32::MAX);
            assert_eq!(rows[509]["id"], "last");
        }
        assert!(requests("other").is_err());
    }

    #[test]
    fn wire_round_trips_without_normalizing_lexical_controls() {
        let rows = requests(PROTOCOLS[0]).unwrap();
        let bytes = encode(&rows).unwrap();
        let lines: Vec<_> = bytes
            .strip_suffix(b"\n")
            .unwrap()
            .split(|&b| b == b'\n')
            .collect();
        assert_eq!(lines.len(), rows.len());
        for (line, row) in lines.iter().zip(&rows) {
            assert!(line.len() < FRAME);
            assert_eq!(serde_json::from_slice::<Value>(line).unwrap(), *row);
        }
        for (i, token) in ["2.0", "2e0", "0.0", "0e0"].iter().enumerate() {
            let field = if i < 2 { "ref" } else { "capability" };
            let line = std::str::from_utf8(lines[393 + i]).unwrap();
            assert_eq!(rows[393 + i]["id"], format!("lex/{token}"));
            assert!(line.contains(&format!("\"{field}\":{token}")));
        }
        let mut wrong = rows[394].clone();
        wrong["params"]["arguments"]["ref"] = json!(2);
        assert!(encode(&[wrong]).is_err());
        assert!(encode(&[call("lex/2e1", json!({}))]).is_err());
    }

    #[test]
    fn frame_and_stream_limits_include_line_feeds() {
        let mut row = call("one", json!({"op":"trial","pad":""}));
        let room = FRAME - serde_json::to_vec(&row).unwrap().len() - 1;
        row["params"]["arguments"]["pad"] = json!("x".repeat(room));
        let count = MAX_BYTES / FRAME;
        assert_eq!(encode(&vec![row.clone(); count]).unwrap().len(), MAX_BYTES);
        assert!(encode(&vec![row.clone(); count + 1]).is_err());
        row["params"]["arguments"]["pad"] = json!("x".repeat(room + 1));
        assert!(encode(&[row]).is_err());
        assert!(encode(&vec![json!({}); REQUESTS + 1]).is_err());
        assert!(encode(&[]).is_err());
    }
}
