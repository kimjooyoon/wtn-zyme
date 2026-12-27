use crate::{Result, Value, hash, json};
use std::collections::BTreeSet;

const VERDICTS: [&str; 3] = ["blocked", "partial", "useful"];
const CAPS: [u64; 9] = [0, 43, 55, 56, 516, 517, 519, 525, 527];
const VERSION: &str = "2025-11-25";
const REPLIES: usize = 126;

fn call(name: &str, args: Value) -> Value {
    json!({"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":name,"arguments":args}})
}

fn trial(args: Value) -> Value {
    call("zyme_trial", args)
}

pub(super) fn requests() -> Result<Vec<Value>> {
    let mut frames = Vec::with_capacity(REPLIES + 1);
    frames.extend([
        json!({"jsonrpc":"2.0","id":0,"method":"initialize","params":{"protocolVersion":VERSION}}),
        json!({"jsonrpc":"2.0","method":"notifications/initialized"}),
        json!({"jsonrpc":"2.0","id":1,"method":"tools/list","params":{}}),
        trial(json!({"op":"trial"})),
    ]);
    let mut id = 2;
    for verdict in VERDICTS {
        for capability in CAPS {
            let next = trial(json!({"op":"next","ref":id}));
            frames.extend([
                trial(json!({"op":"choice"})),
                next.clone(),
                trial(json!({"op":"feedback","ref":id,"verdict":verdict,"capability":capability})),
                next,
            ]);
            id += 4;
        }
    }
    let tally = trial(json!({"op":"tally"}));
    frames.extend([
        tally.clone(),
        call("zyme", json!({"call":"ledger"})),
        trial(json!({"op":"claim_issue"})),
        trial(json!({"op":"daemon"})),
        trial(json!({"op":"choice","args":["path"]})),
    ]);
    let feedback = json!({"op":"feedback","ref":106,"verdict":"useful"});
    for capability in [Value::Null, json!("0"), json!(false)] {
        let mut args = feedback.clone();
        args["capability"] = capability;
        frames.push(trial(args));
    }
    frames.extend([
        trial(feedback),
        trial(json!({"op":"feedback","ref":106,"verdict":"useful","capability":0})),
        tally.clone(),
        trial(json!({"op":"next","ref":106})),
        trial(json!({"op":"next","ref":u32::MAX})),
        trial(json!({"op":"trial"})),
        tally,
    ]);
    if frames.len() != REPLIES + 1 {
        return Err("trial_request_count".into());
    }
    Ok(frames)
}

fn array(value: &Value) -> Result<&[Value]> {
    value
        .as_array()
        .map(Vec::as_slice)
        .ok_or_else(|| "trial_array".into())
}

fn decode(rows: &[Value]) -> Result<Vec<Value>> {
    if rows.len() != REPLIES {
        return Err("trial_reply_count".into());
    }
    let mut data = Vec::with_capacity(REPLIES);
    let mut serial = 0;
    for (i, row) in rows.iter().enumerate() {
        if row["jsonrpc"] != "2.0" || row["id"] != usize::from(i != 0) {
            return Err("trial_reply_id".into());
        }
        if (112..120).contains(&i) {
            let code = if i == 112 { -32601 } else { -32602 };
            if row["error"]["code"] != code || row.get("result").is_some() {
                return Err("trial_forbidden".into());
            }
            data.push(Value::Null);
            continue;
        }
        if row.get("error").is_some() {
            return Err("trial_rpc_error".into());
        }
        let result = &row["result"];
        if i < 2 {
            data.push(Value::Null);
            continue;
        }
        let [part] = array(&result["content"])? else {
            return Err("trial_content".into());
        };
        let fault = matches!(i, 120 | 123);
        if result["isError"] != fault || part["type"] != "text" {
            return Err("trial_status".into());
        }
        let mut value: Value = serde_json::from_str(part["text"].as_str().ok_or("trial_text")?)?;
        if fault {
            data.push(value);
        } else {
            serial += 1;
            let len = array(&value["data"])?.len();
            if value["ref"] != serial || value["n"] != len || value.get("fault").is_some() {
                return Err("trial_session".into());
            }
            data.push(value["data"].take());
        }
    }
    Ok(data)
}

fn schema(rows: &[Value], menu: &Value) -> Result<()> {
    let [tool] = array(&rows[1]["result"]["tools"])? else {
        return Err("trial_tools".into());
    };
    let properties = &tool["inputSchema"]["properties"];
    let options = array(menu)?;
    if rows[0]["result"]["protocolVersion"] != VERSION
        || tool["name"] != "zyme_trial"
        || properties["verdict"]["enum"] != json!(VERDICTS)
        || properties["capability"]["enum"] != json!(CAPS)
        || options.len() != CAPS.len() - 1
    {
        return Err("trial_schema".into());
    }
    let mut names = BTreeSet::new();
    for (item, cap) in options.iter().zip(&CAPS[1..]) {
        let [key, name] = array(item)? else {
            return Err("trial_option".into());
        };
        if key != cap || !names.insert(name.as_str().ok_or("trial_name")?) {
            return Err("trial_menu".into());
        }
    }
    if !options.contains(&json!([519, "task_graph"])) {
        return Err("trial_task_graph".into());
    }
    Ok(())
}

fn entry(value: &Value) -> Result<()> {
    let items = array(value)?;
    let labels = ["scope", "lookup", "lookup", "claim", "entry", "routes"];
    if !items.iter().map(|v| v[0].as_str()).eq(labels.map(Some))
        || items[4][1] != json!({"op":"choice"})
        || !array(&items[5][1])?
            .iter()
            .map(|r| r[0].as_u64())
            .eq((520..=523).map(Some))
    {
        return Err("trial_entry".into());
    }
    for lookup in &items[1..3] {
        if lookup[1] != "GET" || array(lookup)?.last().is_none_or(|v| v != "network_off") {
            return Err("trial_lookup".into());
        }
    }
    Ok(())
}

pub(super) fn check(rows: &[Value]) -> Result<Value> {
    let data = decode(rows)?;
    let menu = &data[4][0][3];
    schema(rows, menu)?;
    entry(&data[2])?;
    for i in 0..27 {
        let n = 3 + i * 4;
        let id = n - 1;
        let slot = i % CAPS.len();
        let cap = CAPS[slot];
        let verdict = VERDICTS[i / CAPS.len()];
        let done = if slot == 0 {
            json!(["done", id])
        } else {
            json!(["done", id, menu[slot - 1]])
        };
        if data[n][0][0] != "verified"
            || data[n + 1][0] != json!(["feedback", id, VERDICTS, menu, [0, "none", 2]])
            || data[n + 2][0] != json!([if cap == 0 { 2 } else { 1 }, "choice", verdict, cap])
            || data[n + 3][0] != done
        {
            return Err("trial_choice".into());
        }
    }
    if data[120]["fault"] != "integrity"
        || data[120]["next"] != json!({"op":"next","ref":106})
        || data[122][0] != json!(["done", 106, [527, "resume_read"]])
        || data[123]["fault"] != "reference"
        || data[123]["next"] != json!({"op":"trial"})
        || data[124] != data[2]
        || data[111] != data[121]
        || data[111] != data[125]
    {
        return Err("trial_recovery".into());
    }
    let ids = &CAPS[1..];
    let digest = hash(&serde_json::to_vec(&json!([VERDICTS, ids, 0]))?);
    let counts = [3; 8];
    let expected = json!(["session", digest, 27, 3, ids, counts]);
    if data[125] != json!([expected]) {
        return Err("trial_tally".into());
    }
    Ok(data[125][0].clone())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn response(payload: Value) -> Value {
        json!({"jsonrpc":"2.0","id":1,"result":payload})
    }

    fn page(id: usize, data: Value) -> Value {
        let text = json!({"ref":id,"n":data.as_array().unwrap().len(),"data":data});
        response(json!({"isError":false,"content":[{"type":"text","text":text.to_string()}]}))
    }

    fn fault(reason: &str, next: Value) -> Value {
        let text = json!({"fault":reason,"at":0,"next":next});
        response(json!({"isError":true,"content":[{"type":"text","text":text.to_string()}]}))
    }

    fn session() -> Vec<Value> {
        let entry = json!([
            ["scope"], ["lookup","GET","network_off"], ["lookup","GET","network_off"],
            ["claim"], ["entry",{"op":"choice"}], ["routes",[[520],[521],[522],[523]]]
        ]);
        let menu = json!([
            [43, "packed_ledger"],
            [55, "rank"],
            [56, "capabilities"],
            [516, "purchase_selection"],
            [517, "purchase_lowering"],
            [519, "task_graph"],
            [525, "json_writer"],
            [527, "resume_read"]
        ]);
        let mut rows = vec![
            json!({"jsonrpc":"2.0","id":0,"result":{"protocolVersion":"2025-11-25"}}),
            response(
                json!({"tools":[{"name":"zyme_trial","inputSchema":{"properties":{
                    "capability":{"enum":CAPS},"verdict":{"enum":VERDICTS}
                }}}]}),
            ),
            page(1, entry.clone()),
        ];
        for (i, frame) in requests().unwrap()[4..112]
            .as_chunks::<4>()
            .0
            .iter()
            .enumerate()
        {
            let id = 2 + 4 * i;
            let args = &frame[2]["params"]["arguments"];
            let cap = &args["capability"];
            let mut done = json!(["done", id]);
            if cap != 0 {
                let item = menu
                    .as_array()
                    .unwrap()
                    .iter()
                    .find(|v| v[0] == *cap)
                    .unwrap();
                done.as_array_mut().unwrap().push(item.clone());
            }
            rows.extend([
                page(id, json!([["verified"]])),
                page(
                    id + 1,
                    json!([["feedback", id, VERDICTS, menu, [0, "none", 2]]]),
                ),
                page(
                    id + 2,
                    json!([[if cap == 0 { 2 } else { 1 }, "choice", args["verdict"], cap]]),
                ),
                page(id + 3, json!([done])),
            ]);
        }
        let ids = &CAPS[1..];
        let digest = hash(json!([VERDICTS, ids, 0]).to_string().as_bytes());
        let tally = json!([["session", digest, 27, 3, ids, [3, 3, 3, 3, 3, 3, 3, 3]]]);
        rows.push(page(110, tally.clone()));
        for i in 0..8 {
            rows.push(
                json!({"jsonrpc":"2.0","id":1,"error":{"code":if i==0 {-32601} else {-32602}}}),
            );
        }
        rows.extend([
            fault("integrity", json!({"op":"next","ref":106})),
            page(111, tally.clone()),
            page(112, json!([["done", 106, [527, "resume_read"]]])),
            fault("reference", json!({"op":"trial"})),
            page(113, entry),
            page(114, tally),
        ]);
        rows
    }

    #[test]
    fn notification_and_rejected_probes_preserve_reference_positions() {
        let q = requests().unwrap();
        assert_eq!(q.len(), 127);
        assert_eq!(q.iter().filter(|r| r.get("id").is_some()).count(), 126);
        assert_eq!(q[1]["method"], "notifications/initialized");
        let args = |i: usize| &q[i]["params"]["arguments"];
        assert_eq!(
            args(6),
            &json!({"op":"feedback","ref":2,"verdict":"blocked","capability":0})
        );
        assert_eq!(
            args(110),
            &json!({"op":"feedback","ref":106,"verdict":"useful","capability":527})
        );
        assert_eq!(q[113]["params"]["name"], "zyme");
        assert_eq!(args(113)["call"], "ledger");
        assert_eq!(args(114)["op"], "claim_issue");
        assert_eq!(args(115)["op"], "daemon");
        assert_eq!(args(116)["args"], json!(["path"]));
        assert_eq!(args(117).get("capability"), Some(&Value::Null));
        assert_eq!(args(118)["capability"], "0");
        assert_eq!(args(119)["capability"], false);
        assert!(args(120).get("capability").is_none());
        assert_eq!(args(121)["capability"], 0);
        assert_eq!(args(124)["ref"], u32::MAX);
    }

    #[test]
    fn rejects_menu_drift_and_enabled_lookups() {
        let rows = session();
        let data = decode(&rows).unwrap();
        let mut menu = data[4][0][3].clone();
        menu[0][1] = menu[1][1].clone();
        assert!(schema(&rows, &menu).is_err());
        let mut menu = data[4][0][3].clone();
        menu[5][1] = json!("other");
        assert!(schema(&rows, &menu).is_err());
        let mut trial = data[2].clone();
        trial[2][2] = json!("network_on");
        assert!(entry(&trial).is_err());
        let mut trial = data[2].clone();
        trial[5][1][3][0] = json!(520);
        assert!(entry(&trial).is_err());
    }

    #[test]
    fn rejects_corrupted_envelopes_feedback_recovery_and_counts() {
        let mut rows = session();
        let tally = check(&rows).unwrap();
        assert_eq!(tally[2], 27);
        assert!(check(&rows[1..]).is_err());
        for (index, replacement) in [
            (0, response(json!({"protocolVersion":VERSION}))),
            (2, page(1, json!([]))),
            (3, page(3, json!([["verified"]]))),
            (9, page(8, json!([[1, "choice", "partial", 43]]))),
            (110, page(109, json!([["done", 106]]))),
            (112, response(json!({}))),
            (119, rows[112].clone()),
            (120, fault("integrity", json!({"op":"next","ref":105}))),
            (122, page(112, json!([["done", 106]]))),
            (123, fault("reference", json!({"op":"next","ref":106}))),
            (125, page(114, json!([["session", "", 26, 3]]))),
        ] {
            let prior = std::mem::replace(&mut rows[index], replacement);
            assert!(check(&rows).is_err(), "row {index}");
            rows[index] = prior;
        }
        let mut wrong = tally;
        wrong[5][7] = json!(2);
        for (i, id) in [(111, 110), (121, 111), (125, 114)] {
            rows[i] = page(id, json!([wrong]));
        }
        assert!(check(&rows).is_err());
    }
}
