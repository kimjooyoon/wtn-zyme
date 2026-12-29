use serde_json::{Value, json};

pub fn request(args: &Value) -> Vec<u8> {
    format!("{}\n{}\n",
        json!({"jsonrpc":"2.0","id":0,"method":"initialize","params":{}}),
        json!({"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"phases","arguments":args}})
    ).into_bytes()
}
