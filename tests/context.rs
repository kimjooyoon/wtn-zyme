use serde_json::{Value, json};
use std::{
    io::Write,
    process::{Command, Stdio},
};
use wtn_zyme::Agent;

#[path = "context/expiry.rs"]
mod expiry;
#[path = "context/fragment.rs"]
mod fragment;
#[path = "context/onboarding.rs"]
mod onboarding;
#[path = "context/tool_budget.rs"]
mod tool_budget;
#[path = "context/tool_identity.rs"]
mod tool_identity;
#[path = "context/via.rs"]
mod via;

fn agent() -> Agent {
    Agent::open(None).unwrap()
}

fn size(v: &Value) -> u64 {
    serde_json::to_vec(&v.to_string()).unwrap().len() as u64 + 5
}

#[test]
fn budget_is_cumulative_and_recoverable() {
    let mut a = agent();
    let mut left = 1739;
    for i in 0..64 {
        let mut q = json!({"call":"operators","tokens":148});
        if i == 0 {
            q["remaining"] = json!(left);
            q["reserve"] = json!(389);
        }
        let v = a.tool(&q);
        if v.is_null() {
            assert!(left - 389 < 112);
            break;
        }
        assert!(size(&v) <= 148);
        let after = v["left"].as_u64().unwrap();
        assert!(after >= 389 && left - after >= size(&v));
        left = after;
    }
    assert!(left < 501);
    assert_eq!(a.tool(&json!({"tokens":4096})), Value::Null);
    let r=a.tool(&json!({"remaining":2048,"tokens":1000,"reserve":2048,"call":"learn","args":[[[1],1],[[2],4]]}));
    assert_eq!(r, Value::Null);
    let v = a.tool(&json!({"remaining":16384,"reserve":0,"tokens":112,"q":"ledger"}));
    assert!(size(&v) <= 112 && v["data"].is_null());
    assert!(v["next"]["tokens"].as_u64().unwrap() > 112);
    let next = a.tool(&v["next"]);
    assert!(size(&next) <= v["next"]["tokens"].as_u64().unwrap());
    let frame = &next["data"][0]["example"];
    let receipt = a.tool(frame);
    assert_eq!(receipt["data"][0][1], 20);
    for limit in 0u64..=480 {
        let reply = a.tool(&json!({"remaining":620,"reserve":347,"tokens":limit,"q":"quote"}));
        if !reply.is_null() {
            assert!(size(&reply) <= limit.min(273));
            assert!(reply["left"].as_u64().unwrap() >= 347);
        }
    }
}

#[test]
fn no_execution_under_floor_and_no_default_budget_reset() {
    let mut a = agent();
    assert_eq!(a.tool(&json!({"tokens":0,"call":"learn"})), Value::Null);
    let skipped = a.tool(&json!({"tokens":111,"call":"price","args":[[1,0]]}));
    assert_eq!(skipped["need"], 112);
    assert_eq!(a.tool(&json!({"tokens":-1})), Value::Null);
    let first = a.tool(&json!({"q":"price","take":0}));
    assert_eq!(first["ref"], 1);
    assert!(first["left"].as_u64().unwrap() < skipped["left"].as_u64().unwrap());
    assert_eq!(
        a.tool(&json!({"call":"price","q":"learn"}))["fault"],
        "shape"
    );
    let fault = a.tool(&json!({"call":"quote","args":[22,50,[[17,2]]]}));
    assert_eq!(fault["fault"], "shape");
    let retry = a.tool(&fault["next"]);
    assert_eq!(retry["data"][0]["example"]["call"], "quote");
    assert_eq!(
        a.tool(&json!({"call":"ledger","args":[["unknown",0,0,0]]}))["fault"],
        "opcode"
    );
}

#[test]
fn cursor_never_executes_twice_and_skips_no_rows() {
    let mut a = agent();
    let data: Vec<_> = (0..317).map(|x| json!([x, 0, 1, x % 2])).collect();
    let stored = a.tool(&json!({"remaining":65536,"take":0,"call":"price_step","args":data}));
    assert!(stored["data"].is_null());
    assert_eq!(stored["n"], 317);
    let mut cursor = json!({"get":stored["ref"],"from":0});
    let mut n = 0;
    loop {
        let cap = 137 + (n % 7) * 27;
        cursor["tokens"] = json!(cap);
        let page = a.tool(&cursor);
        assert!(size(&page) <= cap);
        assert_eq!(page["ref"], stored["ref"]);
        for row in page["data"].as_array().unwrap() {
            assert_eq!(*row, json!([n + 1, 1 - n % 2]));
            n += 1;
        }
        if page["next"].is_null() {
            break;
        }
        cursor = page["next"].clone();
        assert_eq!(cursor["from"], n);
    }
    assert_eq!(n, 317);
    assert_eq!(a.tool(&json!({"get":1,"from":317}))["data"], json!([]));
    assert_eq!(a.tool(&json!({"get":1,"from":318}))["fault"], "arity");
    assert_eq!(agent().tool(&json!({"get":1}))["fault"], "reference");
    for _ in 0..8 {
        a.tool(&json!({"q":"learn"}));
    }
    assert_eq!(a.tool(&json!({"get":1}))["fault"], "reference");
}

#[test]
fn examples_counterexample_and_server_side_reuse() {
    let mut a = agent();
    let seed = a.tool(&json!({"call":"learn","args":[[[0],0],[[2],4]]}));
    let before = seed["ref"].clone();
    let test = json!([[[3], 9]]);
    let fail = a.tool(&json!({"call":"check","ref":before,"args":test}));
    assert_eq!(fail["data"][0]["got"], 6);
    assert_eq!(fail["data"][0]["next"]["ref"], fail["ref"]);
    let better = a.tool(&fail["data"][0]["next"]);
    let after = better["ref"].clone();
    assert_ne!(before, after);
    assert_eq!(
        a.tool(&json!({"call":"check","ref":after,"args":test}))["data"][0]["ok"],
        true
    );
    let x = a.tool(&json!({"call":"run","ref":after,"args":[[5],[7]],"take":0}));
    let y = a.tool(&json!({"call":"run","ref":after,"args":{"get":x["ref"]}}));
    assert_eq!(y["data"], json!([[625], [2401]]));
    assert_eq!(
        a.tool(&json!({"call":"prove","ref":after}))["data"][0]["dag_eq_wasm"],
        true
    );
    assert_eq!(
        a.tool(&json!({"call":"run","ref":before,"args":[[5]]}))["data"],
        json!([[10]])
    );
    assert_eq!(a.request(&json!([25])).unwrap(), json!([25, 16]));
}

#[test]
fn discovery_compiles_and_runs_without_opcode_input() {
    let mut a = agent();
    let list = a.request(&json!([52])).unwrap();
    assert_eq!(list[0], 52);
    let template = a.request(&json!([52,{"q":"compile"}])).unwrap();
    let recipe = a.tool(&template[1]["data"][0]["example"]);
    let mut run = recipe["data"][0]["next"].clone();
    run["args"] = json!([[13]]);
    assert_eq!(a.tool(&run)["data"], json!([[26]]));
    let graph = a.tool(&json!({"call":"graph","ref":recipe["ref"]}));
    assert!(graph["n"].as_u64().unwrap() >= 3);
    assert_eq!(
        a.tool(&json!({"call":"run","ref":recipe["ref"],"args":[[u64::MAX]]}))["fault"],
        "arithmetic"
    );
    let book = a.tool(&json!({"call":"ledger","args":[["grant",1,0,50],["pay",1,2,20]],"take":0}));
    let doubled =
        a.tool(&json!({"call":"run","ref":recipe["ref"],"args":{"get":book["ref"],"col":1}}));
    assert_eq!(doubled["data"], json!([[100], [60]]));
    assert_eq!(
        a.tool(&json!({"call":"ledger","args":[["balance",1,0,0]]}))["data"][0][1],
        0
    );
    for name in [
        "price",
        "quote",
        "split_fee",
        "priced_offers",
        "name",
        "price_step",
        "spend",
        "status",
        "opportunities",
        "route",
        "terms",
        "operators",
        "events",
        "learn",
    ] {
        let entry = a.tool(&json!({"q":name,"remaining":4096}));
        let example = &entry["data"][0]["example"];
        assert_eq!(example["call"], name);
        let value = a.tool(example);
        assert!(
            value["fault"].is_null() && !value["data"].is_null(),
            "{name} {value}"
        );
    }
}

#[test]
fn mcp_stdio_is_single_tool_and_bounded() {
    let denied = Command::new(env!("CARGO_BIN_EXE_wtn-zyme"))
        .args(["17", "0"])
        .env_clear()
        .env("ZYME_MCP_PROOF", "missing")
        .output()
        .unwrap();
    assert!(!denied.status.success() && denied.stdout.is_empty());
    for args in [vec!["17"], vec!["17", "741", "0", "missing"]] {
        let denied = Command::new(env!("CARGO_BIN_EXE_wtn-zyme"))
            .args(args)
            .env_clear()
            .output()
            .unwrap();
        assert!(!denied.status.success() && denied.stdout.is_empty());
    }
    let mut p = Command::new(env!("CARGO_BIN_EXE_wtn-zyme"))
        .args(["17", "0"])
        .env_clear()
        .env("PATH", "")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut input = p.stdin.take().unwrap();
    for (i,(method,params)) in [
        ("tools/list",json!({})),
        ("initialize",json!({"protocolVersion":"2025-11-25","capabilities":{},"clientInfo":{"name":"x","version":"1"}})),
        ("notifications/initialized",json!({})),
        ("tools/list",json!({})),
        ("tools/call",json!({"name":"zyme","arguments":{"q":"quote","tokens":270}})),
        ("tools/call",json!({"name":"zyme","arguments":{"call":"quote","args":[22,50,[[17,0],[19,1]]]}})),
        ("tools/call",json!({"name":"zyme","arguments":{"tokens":0}})),
        ("tools/call",json!({"name":"none"})),
        ("ping",json!({})),
        ("tools/call",json!({"name":"zyme","arguments":{"q":"?"}})),
        ("tools/call",json!({"name":"zyme","arguments":{"q":"??comments","tokens":180}})),
        ("tools/call",json!({"name":"zyme","arguments":{"call":"find","args":["guard","comments","excluded","append","requires","host_authority","claim_issue","needs_17"]}})),
    ].into_iter().enumerate(){
        let mut packet=json!({"jsonrpc":"2.0","method":method,"params":params});
        if i!=2{packet["id"]=json!(i)}
        writeln!(input,"{packet}").unwrap();
    }
    drop(input);
    let out = p.wait_with_output().unwrap();
    assert!(out.status.success());
    let r: Vec<Value> = String::from_utf8(out.stdout)
        .unwrap()
        .lines()
        .map(|s| serde_json::from_str(s).unwrap())
        .collect();
    assert_eq!(r.len(), 11);
    assert_eq!(r[0]["error"]["code"], -32002);
    assert_eq!(r[1]["result"]["capabilities"], json!({"tools":{}}));
    assert_eq!(r[2]["result"]["tools"].as_array().unwrap().len(), 1);
    assert!(r[2].to_string().len() < 1024);
    let value = |i: usize| {
        serde_json::from_str::<Value>(r[i]["result"]["content"][0]["text"].as_str().unwrap())
            .unwrap()
    };
    assert!(size(&value(3)) <= 270);
    assert_eq!(value(3)["data"][0]["example"]["call"], "quote");
    assert_eq!(value(4)["data"], json!([[36, 17, 50, 3, 1, 28, 8]]));
    assert_eq!(r[5]["result"]["content"], json!([]));
    assert_eq!(r[6]["error"]["code"], -32602);
    assert_eq!(r[7]["id"], 8);
    assert_eq!(value(8)["data"][9][1], "guard");
    assert_eq!(value(8)["data"][10][1], "match");
    assert!(size(&value(9)) <= 180);
    assert_eq!(value(9)["data"][1][1], "because");
    assert_eq!(value(10)["data"], json!([[1, 3]]));
}

#[test]
fn advertised_bootstrap_and_budgeted_dataflow() {
    let config: Value = serde_json::from_str(include_str!("../context.json")).unwrap();
    let entry: Value = serde_json::from_str(include_str!("../README.md")).unwrap();
    let rpc: Value = serde_json::from_str(include_str!("../mcp.json")).unwrap();
    assert_eq!(
        rpc["mcpServers"]["zyme"]["command"],
        "./target/release/wtn-zyme-source"
    );
    assert_eq!(entry["tx"], config["bootstrap"]["tx"]);
    let packet = hex::decode(entry["tx"].as_str().unwrap()).unwrap();
    assert_eq!(
        packet.len(),
        u32::from_le_bytes(packet[..4].try_into().unwrap()) as usize + 4
    );
    assert_eq!(
        rmp_serde::from_slice::<Value>(&packet[4..]).unwrap(),
        json!([52])
    );
    assert_eq!(
        rpc["mcpServers"][entry["tool"].as_str().unwrap()]["args"],
        json!(["17"])
    );
    let mut a = agent();
    let queries = config["queries"].as_array().unwrap();
    let results: Vec<_> = queries.iter().map(|q| a.tool(q)).collect();
    assert_eq!(results[1]["data"][0]["example"], queries[2]);
    assert_eq!(results[5]["data"][0]["next"], queries[6]);
    assert_eq!(results[7]["n"], 2);
    assert!(results[7]["data"].is_null());
    assert_eq!(results[8]["data"], json!([[121]]));
    assert_eq!(results[9]["data"], json!([[14641], [20736]]));
    assert_eq!(results[10]["data"][0]["dag_eq_wasm"], true);
    let data: Vec<_> = (0..4096).map(|i| json!([i, 0, 1, i % 2])).collect();
    let rec =
        a.tool(&json!({"call":"price_step","args":data,"remaining":2048,"reserve":1024,"take":0}));
    assert_eq!(rec["n"], 4096);
    assert!(rec["data"].is_null());
    let last = a.tool(&json!({"get":rec["ref"],"from":4095,"tokens":128}));
    assert!(size(&last) <= 128 && last["left"].as_u64().unwrap() >= 1024);
    assert_eq!(last["data"], json!([[4096, 0]]));
}

#[test]
fn selected_numeric_ledger() {
    let mut a = agent();
    let spec = a.tool(&json!({"q":"ledger"}))["data"][0].clone();
    assert_eq!(spec["packed"], json!([51, 69]));
    let sample = a.tool(&spec["example"]);
    assert_eq!(sample["data"][0][1], 20);
    assert_eq!(
        a.tool(&json!({"call":"ledger","args":spec["select"]}))["data"],
        json!([[1]])
    );
    let r = a.tool(&json!({"call":"ledger","args":[7,[3,1,0,50],[7,1,2,20],[4,2,0,3],[0,2,0,0]]}));
    assert_eq!(
        r["data"],
        json!([[1, 50, 0], [1, 30, 0], [0, 0, 0], [1, 19, 0]])
    );
    for mask in [0, 2, 2048, 2049] {
        assert!(
            a.tool(&json!({"call":"ledger","args":[mask,[0,0,0,0]]}))
                .get("fault")
                .is_some()
        );
    }
}

#[test]
fn context_charge_uses_pre_debit_left_and_one_stable_reference() {
    let mut a = agent();
    let mut left = 10000u64;
    let mut read = |q: Value| {
        let mut out = a.tool(&q);
        let next = out["left"].as_u64().unwrap();
        out["left"] = json!(left);
        assert_eq!(left - next, size(&out));
        assert!(next >= 500);
        left = next;
        out
    };
    let args: Vec<_> = (0..317).map(|i| json!([i, 0, 1, i % 2])).collect();
    let index =
        read(json!({"remaining":10000,"reserve":500,"call":"price_step","args":args,"take":0}));
    let mut start = 0;
    while start < 317 {
        let v = read(
            json!({"get":index["ref"],"from":start,"take":64,"tokens":([128,384,512,4096][start%4])}),
        );
        assert_eq!(v["ref"], index["ref"]);
        let rows = v["data"].as_array().unwrap();
        assert!(!rows.is_empty());
        for row in rows {
            assert_eq!(row, &json!([start + 1, 1 - start % 2]));
            start += 1;
        }
        if start < 317 {
            assert_eq!(v["next"], json!({"get":index["ref"],"from":start}));
        } else {
            assert!(v.get("next").is_none());
        }
    }
    assert_eq!(start, 317);
    let scope: Value = serde_json::from_str(include_str!("../proof/ledger/scope.json")).unwrap();
    for p in scope["kernel"]["budget"]["proofs"].as_array().unwrap() {
        assert!(
            include_str!("../proof/ledger/Check.lean")
                .contains(&format!("``{},", p.as_str().unwrap()))
        );
    }
}
