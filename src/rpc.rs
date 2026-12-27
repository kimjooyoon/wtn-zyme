use serde_json::{Value, json};
use std::io::{BufRead, Read, Write};
use wtn_zyme::{Agent, Fault};

const VERSIONS: [&str; 3] = ["2025-11-25", "2025-06-18", "2025-03-26"];
const LIMIT: usize = 1 << 20;

fn definition() -> Value {
    let number = json!({"type":"integer","minimum":0});
    json!({
        "name":"zyme",
        "description":"WTN|English ASCII|{} calls|q examples|?term status|??term why|q=? find grammar|ref program|args={get,col?} reuse|follow next|next.at UTF8 offset, concat part then JSON|take=0 handle|ledger sim|quote math only|buy via WTN quote.buy|tokens=min(UTF8 bytes,remaining-reserve,4096)|remaining resets left|8+2 handles|task trial>run>next>feedback|issues>claim_issue>release_issue|daemon",
        "inputSchema":{"type":"object","additionalProperties":false,"properties":{
            "q":{"type":"string","maxLength":64},
            "call":{"type":"string","maxLength":64},
            "args":{"type":["array","object"]},
            "ref":number,"get":number,"from":number,
            "at":{"type":"integer","minimum":0,"maximum":262144},
            "take":{"type":"integer","minimum":0,"maximum":64},
            "tokens":number,"remaining":number,"reserve":number
        }}
    })
}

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

struct Server {
    state: State,
    agent: Agent,
}

impl Server {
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
            "tools/list" if p["cursor"].is_null() => json!({"tools":[definition()]}),
            "tools/list" => return Some(error(id, -32602)),
            "tools/call" => {
                if p["name"] != "zyme" {
                    return Some(error(id, -32602));
                }
                let empty = json!({});
                let args = p.get("arguments").unwrap_or(&empty);
                if !args.is_object() {
                    return Some(error(id, -32602));
                }
                let v = self.agent.tool(args);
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

fn managed() -> Result<Agent, Fault> {
    let mut agent = Agent::managed()?;
    let Some(dir) = std::env::var_os("ZYME_IMPACT") else {
        return Ok(agent);
    };
    let file = |id: u64| -> Result<Value, Fault> {
        let path = std::path::Path::new(&dir).join(format!("{id}.json"));
        let m = path.symlink_metadata().map_err(|_| (11, 0))?;
        if !m.is_file() || m.len() > LIMIT as u64 {
            return Err((31, 0));
        }
        let mut buf = Vec::new();
        std::fs::File::open(path)
            .and_then(|f| f.take(LIMIT as u64 + 1).read_to_end(&mut buf))
            .map_err(|_| (11, 0))?;
        if buf.len() > LIMIT {
            return Err((31, 0));
        }
        serde_json::from_slice(&buf).map_err(|_| (13, 0))
    };
    let receipt = file(35)?;
    let schema = agent.request(&json!([60]))?;
    let body = &receipt[2];
    if receipt[0] != 60 || schema[1] != body[0] || body[1][2] != file(21)? {
        return Err((31, 0));
    }
    let ids = schema[2].as_array().ok_or((31, 0))?;
    let pins = body[2]
        .as_array()
        .filter(|r| r.len() <= ids.len())
        .ok_or((31, 0))?;
    let mut input = vec![];
    for pin in pins {
        if !ids.contains(&pin[0]) {
            return Err((31, 0));
        }
        input.push(json!([pin[0], file(pin[0].as_u64().ok_or((31, 0))?)?]));
    }
    if agent.request(&json!([60, body[1], input]))? != receipt {
        return Err((31, 0));
    }
    Ok(agent)
}

pub fn serve(
    mut input: impl BufRead,
    mut out: impl Write,
    profile: Option<(&str, &str)>,
) -> Result<(), Fault> {
    let mut agent = managed()?;
    if let Some((digest, path)) = profile {
        let info = std::fs::symlink_metadata(path).map_err(|_| (11, 0))?;
        if !info.is_file() || info.len() > 16384 {
            return Err((31, 0));
        }
        let mut buf = Vec::with_capacity(info.len() as usize);
        std::fs::File::open(path)
            .and_then(|f| f.take(16385).read_to_end(&mut buf))
            .map_err(|_| (11, 0))?;
        agent.bind_claim_profile(&buf, digest)?;
    }
    let mut server = Server {
        state: State::New,
        agent,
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
