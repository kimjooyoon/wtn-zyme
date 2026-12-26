use serde_json::{Value, json};
use std::io::{self, BufRead, Read, Write};
use wtn_zyme::Agent;

const LIMIT: usize = 4096;
const VERSIONS: [&str; 3] = ["2025-11-25", "2025-06-18", "2025-03-26"];
fn description() -> Value {
    json!({"name":"zyme_trial","description":"Local replay. trial -> choice -> next(ref) -> feedback(ref,verdict,capability) -> next(ref). 0 ends without selection. No upload.",
    "annotations":{"readOnlyHint":true,"openWorldHint":false,"destructiveHint":false},
    "inputSchema":{"type":"object","required":["op"],"additionalProperties":false,"properties":{
        "op":{"enum":["trial","choice","next","feedback","tally"]},
        "ref":{"type":"integer","minimum":1,"maximum":u32::MAX},
        "verdict":{"enum":["blocked","partial","useful"]},
        "capability":{"enum":[0,43,55,56,516,517,519,525,527]}
    }}})
}
fn command(v: &Value) -> Option<Value> {
    let entries = v.as_object()?.len();
    let id = || {
        v["ref"]
            .as_u64()
            .filter(|n| *n > 0 && *n <= u32::MAX as u64)
    };
    Some(match (v["op"].as_str()?, entries) {
        ("trial", 1) => json!(["trial"]),
        ("choice", 1) => json!(["run", "choice", [25, 1]]),
        ("tally", 1) => json!(["tally"]),
        ("next", 2) => json!(["next", id()?]),
        ("feedback", 4) => {
            let verdict = v["verdict"].as_str()?;
            let cap = v["capability"].as_u64()?;
            if !matches!(verdict, "blocked" | "partial" | "useful")
                || !matches!(cap, 0 | 43 | 55 | 56 | 516 | 517 | 519 | 525 | 527)
            {
                return None;
            }
            json!(["feedback", id()?, verdict, cap])
        }
        _ => return None,
    })
}

fn error(id: &Value, code: i32) -> Value {
    json!({"jsonrpc":"2.0","id":id,"error":{"code":code,"message":"rejected"}})
}
fn handle(agent: &mut Agent, phase: &mut u8, p: &Value) -> Option<Value> {
    let id = &p["id"];
    let method = p["method"].as_str();
    if p["jsonrpc"] != "2.0" || method.is_none() {
        return Some(error(&Value::Null, -32600));
    }
    if p.get("id").is_none() {
        if method == Some("notifications/initialized") && *phase == 1 {
            *phase = 2
        }
        return None;
    }
    if !(id.is_i64() || id.is_u64() || id.as_str().is_some_and(|s| s.len() <= 128)) {
        return Some(error(&Value::Null, -32600));
    }
    let params = &p["params"];
    let result = match method? {
        "initialize" if *phase == 0 && params["protocolVersion"].is_string() => {
            *phase = 1;
            let version = params["protocolVersion"]
                .as_str()
                .filter(|v| VERSIONS.contains(v))
                .unwrap_or(VERSIONS[0]);
            json!({"protocolVersion":version,"serverInfo":{"name":"wtn-zyme-trial","version":env!("CARGO_PKG_VERSION")},"capabilities":{"tools":{}}})
        }
        "ping" => json!({}),
        _ if *phase != 2 => return Some(error(id, -32002)),
        "tools/list" if params["cursor"].is_null() => json!({"tools":[description()]}),
        "tools/call" if params["name"] == "zyme_trial" => {
            let Some(args) = command(&params["arguments"]) else {
                return Some(error(id, -32602));
            };
            let result =
                agent.tool(&json!({"call":"task","args":args,"tokens":1024,"remaining":4096}));
            json!({"content":[{"type":"text","text":result.to_string()}],"isError":result.get("fault").is_some()||result.is_null()})
        }
        _ => return Some(error(id, -32601)),
    };
    Some(json!({"jsonrpc":"2.0","id":id,"result":result}))
}

fn main() -> io::Result<()> {
    let mut agent = Agent::open(None).map_err(|_| io::ErrorKind::InvalidData)?;
    let mut phase = 0;
    let mut line = Vec::with_capacity(LIMIT);
    let mut input = io::stdin().lock();
    let mut out = io::stdout().lock();
    loop {
        line.clear();
        let len = (&mut input)
            .take(LIMIT as u64)
            .read_until(b'\n', &mut line)?;
        if len == 0 {
            return Ok(());
        }
        let reply = if len == LIMIT {
            if line.last() != Some(&b'\n') {
                input.skip_until(b'\n')?;
            }
            error(&Value::Null, -32600)
        } else if let Ok(packet) = serde_json::from_slice(&line) {
            let Some(value) = handle(&mut agent, &mut phase, &packet) else {
                continue;
            };
            value
        } else {
            error(&Value::Null, -32700)
        };
        serde_json::to_writer(&mut out, &reply)?;
        out.write_all(b"\n")?;
        out.flush()?;
    }
}
