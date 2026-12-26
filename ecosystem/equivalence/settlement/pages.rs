#[path = "../order/page.rs"]
mod page;
use page::charge;
pub use page::{choose, serve};
use serde_json::{Value, json};
use std::io;

pub fn hold<T: From<Vec<Value>>>(rows: &mut Vec<T>, reply: &Value) -> io::Result<()> {
    let entries = match reply {
        Value::String(text) => text.lines().map(Value::from).collect::<Vec<_>>(),
        Value::Object(fields) if fields.contains_key("found") => {
            let mut body = vec![json!({"error":reply["error"]})];
            body.extend(
                reply["found"]
                    .as_array()
                    .ok_or(io::ErrorKind::InvalidData)?
                    .iter()
                    .cloned(),
            );
            body
        }
        _ => vec![reply.clone()],
    };
    if entries.len() > 4096 || entries.iter().any(|v| charge(v) > 3760) {
        return Err(io::ErrorKind::InvalidData.into());
    }
    rows.push(entries.into());
    Ok(())
}
