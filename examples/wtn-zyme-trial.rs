use serde_json::{Value, json};
use std::io::{self, BufRead, Read, Write};
use wtn_zyme::Agent;

const LIMIT: usize = 4096;
const VERSIONS: [&str; 3] = ["2025-11-25", "2025-06-18", "2025-03-26"];
const COMMANDS: [(&str, &[&str]); 5] = [
    ("trial", &[]),
    ("choice", &[]),
    ("next", &["ref"]),
    ("feedback", &["ref", "verdict", "capability"]),
    ("tally", &[]),
];

struct Surface {
    ids: Vec<Value>,
    names: Vec<Value>,
    metrics: Vec<Value>,
    verdicts: Vec<Value>,
}
impl Surface {
    fn load() -> Option<Self> {
        let cfg: Value =
            serde_json::from_str(include_str!("../src/agent/context/tasks/catalog.json")).ok()?;
        let probe: Value =
            serde_json::from_str(include_str!("../proof/induction/choice/probe.json")).ok()?;
        let mut graph = Agent::open(None).ok()?;
        let mut names = |ids: &Value| -> Option<Vec<Value>> {
            ids.as_array()?.iter().map(|id| {
                let row = graph.tool(&json!({"call":"find","args":["show",id],"take":1,"tokens":320,"remaining":2048}));
                let node = &row["data"][0];
                if node[0] != *id || id.as_u64()? == 0 {return None}
                Some(json!([id,node[1].as_str()?]))
            }).collect()
        };
        let mut ids = vec![json!(0)];
        ids.extend_from_slice(cfg["capabilities"].as_array()?);
        Some(Self {
            ids,
            names: names(&cfg["capabilities"])?,
            metrics: names(&probe["metrics"])?,
            verdicts: cfg["verdicts"].as_array()?.clone(),
        })
    }
    fn project(&self, args: &Value, mut reply: Value) -> Option<Value> {
        if let Some(reason) = reply.get("fault") {
            let mut error = json!({"fault": reason, "at":reply["at"]});
            match reason.as_str()? {
                "integrity" if args["op"] == "feedback" => {
                    error["next"] = json!({"op":"next","ref":args["ref"]});
                }
                "reference" => error["next"] = json!({"op":"trial"}),
                _ => {}
            }
            return Some(error);
        }
        let rows = reply.get_mut("data")?.as_array_mut()?;
        match args["op"].as_str()? {
            "trial" => {
                rows.retain(|r| matches!(r[0].as_str(), Some("scope" | "lookup" | "claim")));
                rows.push(json!(["entry",{"op":"choice"}, {"op":"next","ref":"choice.ref"}]));
                rows.push(json!(["routes", self.metrics, 0, "hold"]));
            }
            "next" => {
                let [row] = rows.as_mut_slice() else {
                    return None;
                };
                if row["call"] == "find" && row["args"][0] == "show" {
                    let name = self.names.iter().find(|pair| pair[0] == row["args"][1])?;
                    *row = json!(["done", args["ref"], name]);
                } else if row[0] == "feedback" && row[3].as_array()?.as_slice() == &self.ids[1..] {
                    row[3] = json!(self.names);
                } else if row[0] != "done" {
                    return None;
                }
            }
            _ => {}
        }
        let n = rows.len();
        Some(json!({"ref":reply["ref"],"n":n,"data":reply["data"]}))
    }
    fn description(&self) -> Value {
        let properties = json!({
            "op":{"enum":COMMANDS.map(|(op, _)| op)},
            "ref":{"type":"integer","minimum":1,"maximum":u32::MAX},
            "verdict":{"enum":self.verdicts},
            "capability":{"enum":self.ids}
        });
        let mut schema = json!({"maxProperties":1});
        for (op, fields) in COMMANDS {
            if fields.is_empty() {
                continue;
            }
            let mut branch = json!({"required":fields});
            if fields.len() + 1 < properties.as_object().unwrap().len() {
                branch["maxProperties"] = (fields.len() + 1).into();
            }
            schema = json!({"if":{"properties":{"op":{"const":op}}},"then":branch,"else":schema});
        }
        schema["type"] = json!("object");
        schema["required"] = json!(["op"]);
        schema["default"] = json!({"op":"trial"});
        schema["additionalProperties"] = json!(false);
        schema["properties"] = properties;
        json!({"name":"zyme_trial","description":"Local replay. trial -> choice -> next(ref) -> feedback(ref,verdict,capability) -> next(ref). 0 ends without selection. No upload.",
        "annotations":{"readOnlyHint":true,"openWorldHint":false,"destructiveHint":false},
        "inputSchema":schema})
    }
    fn command(&self, v: &Value) -> Option<Value> {
        let op = v["op"].as_str()?;
        let (_, fields) = COMMANDS.iter().find(|(name, _)| *name == op)?;
        let args = v.as_object()?;
        if args.len() != fields.len() + 1 || !fields.iter().all(|&key| args.contains_key(key)) {
            return None;
        }
        let id = || {
            v["ref"]
                .as_u64()
                .filter(|n| *n > 0 && *n <= u32::MAX as u64)
        };
        Some(match op {
            "trial" => json!(["trial"]),
            "choice" => json!(["run", "choice", [25, 1]]),
            "tally" => json!(["tally"]),
            "next" => json!(["next", id()?]),
            "feedback" => {
                let verdict = v["verdict"].as_str()?;
                let cap = v["capability"].as_u64()?;
                if !self.verdicts.contains(&v["verdict"]) || !self.ids.contains(&v["capability"]) {
                    return None;
                }
                json!(["feedback", id()?, verdict, cap])
            }
            _ => return None,
        })
    }
}

fn error(id: &Value, code: i32) -> Value {
    json!({"jsonrpc":"2.0","id":id,"error":{"code":code,"message":"rejected"}})
}
fn handle(agent: &mut Agent, surface: &Surface, phase: &mut u8, p: &Value) -> Option<Value> {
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
        "tools/list" if params["cursor"].is_null() => json!({"tools":[surface.description()]}),
        "tools/call" if params["name"] == "zyme_trial" => {
            let Some(args) = surface.command(&params["arguments"]) else {
                return Some(error(id, -32602));
            };
            let result =
                agent.tool(&json!({"call":"task","args":args,"tokens":1024,"remaining":4096}));
            let Some(result) = surface.project(&params["arguments"], result) else {
                return Some(error(id, -32603));
            };
            json!({"content":[{"type":"text","text":result.to_string()}],"isError":result.get("fault").is_some()||result.is_null()})
        }
        _ => return Some(error(id, -32601)),
    };
    Some(json!({"jsonrpc":"2.0","id":id,"result":result}))
}

fn main() -> io::Result<()> {
    let surface = Surface::load().ok_or(io::ErrorKind::InvalidData)?;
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
            let Some(value) = handle(&mut agent, &surface, &mut phase, &packet) else {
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
