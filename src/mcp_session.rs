use crate::rpc;
use serde_json::{Value, json};
use std::io::{self, Read};
use wtn_zyme::{Agent, Fault};

pub(crate) fn definition() -> Value {
    let number = json!({"type":"integer","minimum":0});
    json!({
        "name":"zyme",
        "description":"WTN. {} recent. q=?term searches all. q=?+goal ranks up to 3 graph paths with inspect calls. q=??key explains. Before create, call=task args=[match,name|terms|plan]. No implicit dispatch. tokens in bytes.",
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

pub(crate) fn evidence(dir: &std::path::Path, id: u64) -> Result<Option<Value>, Fault> {
    let path = dir.join(format!("{id}.json"));
    let m = match path.symlink_metadata() {
        Ok(m) => m,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(_) => return Err((11, 0)),
    };
    if !m.is_file() || m.len() > rpc::LIMIT as u64 {
        return Err((31, 0));
    }
    if m.len() == 0 {
        return Ok(None);
    }
    let data = bounded(std::fs::File::open(path).map_err(|_| (11, 0))?)?;
    serde_json::from_slice(&data).map(Some).map_err(|_| (13, 0))
}

pub(crate) fn bounded(reader: impl Read) -> Result<Vec<u8>, Fault> {
    let mut data = Vec::new();
    reader
        .take(rpc::LIMIT as u64 + 1)
        .read_to_end(&mut data)
        .map_err(|_| (11, 0))?;
    if data.len() > rpc::LIMIT {
        return Err((31, 0));
    }
    Ok(data)
}

fn attach(agent: &mut Agent) -> Result<Value, Fault> {
    let Some(dir) = std::env::var_os("ZYME_IMPACT") else {
        return Ok(Value::Null);
    };
    let file = |id| evidence(std::path::Path::new(&dir), id)?.ok_or((11, 0));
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
    Ok(receipt)
}

pub(crate) fn prepare(agent: &mut Agent, profile: Option<(&str, &str)>) -> Result<Value, Fault> {
    let receipt = attach(agent)?;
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
    Ok(json!([profile.map(|v| v.0), receipt]))
}
