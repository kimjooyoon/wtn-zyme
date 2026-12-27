use super::queue::PROTOCOLS;
use crate::{Result, Value, json};
mod choice;
mod grid;
mod runner;
mod schema;
mod validate;

fn exact_ids(requests: &[Value], replies: &[Value]) -> Result<()> {
    let mut r = replies.iter();
    for request in requests {
        if let Some(id) = request.get("id") {
            let reply = r.next().ok_or("trial_reply_missing")?;
            if reply.get("id") != Some(id)
                || reply["jsonrpc"] != "2.0"
                || reply.get("result").is_some() == reply.get("error").is_some()
            {
                return Err("trial_reply_binding".into());
            }
        }
    }
    if r.next().is_some() {
        return Err("trial_reply_extra".into());
    }
    Ok(())
}

pub(super) fn feedback() -> Result<Value> {
    let req = choice::requests()?;
    let mut lines = Vec::new();
    for row in &req {
        serde_json::to_writer(&mut lines, row)?;
        lines.push(b'\n');
    }
    let answers = runner::run(&lines)?;
    exact_ids(&req, &answers)?;
    choice::check(&answers)
}

pub(super) fn matrix() -> Result<Value> {
    let mut each = None;
    for protocol in PROTOCOLS {
        let req = grid::requests(protocol)?;
        let answers = runner::run(&grid::encode(&req)?)?;
        exact_ids(&req, &answers)?;
        let mut report = validate::check(protocol, &req, &answers)?;
        if report.as_object_mut().and_then(|m| m.remove("protocol")) != Some(json!(protocol))
            || each.as_ref().is_some_and(|old| old != &report)
        {
            return Err("trial_protocol_drift".into());
        }
        each = Some(report);
    }
    Ok(json!({"v":1,"protocols":PROTOCOLS,"each":each.ok_or("trial_empty")?}))
}

#[test]
fn notification_never_advances_reply_sequence() {
    let input = [
        json!({"id":1}),
        json!({"method":"notifications/initialized"}),
        json!({"id":"1"}),
    ];
    let mut output = [
        json!({"id":1,"jsonrpc":"2.0","result":{}}),
        json!({"id":"1","jsonrpc":"2.0","error":{"code":-32602}}),
    ];
    exact_ids(&input, &output).unwrap();
    assert!(exact_ids(&input, &output[..1]).is_err());
    assert!(exact_ids(&input[..2], &output).is_err());
    output[0]["error"] = json!({});
    assert!(exact_ids(&input, &output).is_err());
    output[0].as_object_mut().unwrap().remove("error");
    output.reverse();
    assert!(exact_ids(&input, &output).is_err());
}
