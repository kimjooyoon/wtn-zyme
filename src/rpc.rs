use serde_json::{Value, json};
use std::io::{BufRead, Read, Write};
use wtn_zyme::Fault;

const VERSIONS: [&str; 3] = ["2025-11-25", "2025-06-18", "2025-03-26"];
pub const LIMIT: usize = 1 << 20;

fn error(id: &Value, code: i32) -> Value {
    let message = match code {
        -32700 => "Parse error",
        -32600 => "Invalid Request",
        -32601 => "Method not found",
        -32602 => "Invalid params",
        _ => "Not initialized",
    };
    json!({"jsonrpc":"2.0","id":id,"error":{"code":code,"message":message}})
}

#[derive(PartialEq)]
enum State {
    New,
    Starting,
    Ready,
}

struct Server<F> {
    state: State,
    definition: Value,
    dispatch: F,
}

impl<F: FnMut(&Value) -> Value> Server<F> {
    fn handle(&mut self, request: &Value) -> Option<Value> {
        let id = &request["id"];
        let method = request["method"].as_str();
        if request["jsonrpc"] != "2.0" || method.is_none() {
            return Some(error(&Value::Null, -32600));
        }
        if request.get("id").is_none() {
            if self.state == State::Starting && method == Some("notifications/initialized") {
                self.state = State::Ready;
            }
            return None;
        }
        if !(id.is_i64() || id.is_u64() || id.as_str().is_some_and(|x| x.len() <= 256)) {
            return Some(error(&Value::Null, -32600));
        }
        let p = &request["params"];
        if !p.is_null() && !p.is_object() {
            return Some(error(id, -32602));
        }
        let result = match method? {
            "ping" => json!({}),
            "initialize" if self.state == State::New => {
                let Some(v) = p["protocolVersion"].as_str() else {
                    return Some(error(id, -32602));
                };
                let version = if VERSIONS.contains(&v) {
                    v
                } else {
                    VERSIONS[0]
                };
                self.state = State::Starting;
                json!({"protocolVersion":version,"capabilities":{"tools":{}},"serverInfo":{"name":"zyme","version":env!("CARGO_PKG_VERSION")}})
            }
            _ if self.state != State::Ready => return Some(error(id, -32002)),
            "tools/list" if p["cursor"].is_null() => json!({"tools":[self.definition]}),
            "tools/list" => return Some(error(id, -32602)),
            "tools/call" => {
                if p["name"] != self.definition["name"] {
                    return Some(error(id, -32602));
                }
                let empty = json!({});
                let args = p.get("arguments").unwrap_or(&empty);
                if !args.is_object() {
                    return Some(error(id, -32602));
                }
                let v = (self.dispatch)(args);
                if v.is_null() {
                    json!({"content":[],"isError":true})
                } else {
                    json!({"content":[{"type":"text","text":v.to_string()}],"isError":v.get("fault").is_some()||v.get("need").is_some()})
                }
            }
            _ => return Some(error(id, -32601)),
        };
        Some(json!({"jsonrpc":"2.0","id":id,"result":result}))
    }
}

pub fn serve(
    mut input: impl BufRead,
    mut out: impl Write,
    definition: Value,
    dispatch: impl FnMut(&Value) -> Value,
) -> Result<(), Fault> {
    let mut server = Server {
        state: State::New,
        definition,
        dispatch,
    };
    let mut line = Vec::new();
    let ioerr = |_| (11, 0);
    loop {
        line.clear();
        let size = (&mut input)
            .take(LIMIT as u64)
            .read_until(b'\n', &mut line)
            .map_err(ioerr)?;
        if size == 0 {
            return Ok(());
        }
        let reply = if size == LIMIT {
            if line.last() != Some(&b'\n') {
                input.skip_until(b'\n').map_err(ioerr)?;
            }
            error(&Value::Null, -32600)
        } else {
            match serde_json::from_slice(&line) {
                Err(_) => error(&Value::Null, -32700),
                Ok(packet) => match server.handle(&packet) {
                    None => continue,
                    Some(reply) => reply,
                },
            }
        };
        serde_json::to_writer(&mut out, &reply).map_err(|_| (11, 0))?;
        out.write_all(b"\n").map_err(ioerr)?;
        out.flush().map_err(ioerr)?;
    }
}
