use serde_json::{Value, json};
use wtn_zyme::Agent;

#[test]
fn quote_schema_is_spend_presence_and_not_authority() {
    let mut a = Agent::open(None).unwrap();
    let data: Value = serde_json::from_str(include_str!("../ecosystem/protocol.json")).unwrap();
    let names = a.tool(&json!({"q":"quote","tokens":270}))["data"][0]["out"].clone();
    assert_eq!(
        names,
        json!([
            "cost",
            "stake",
            "balance",
            "shortfall",
            "spend.is_some",
            "free",
            "earned"
        ])
    );
    let mut cols = names;
    for i in [5, 6] {
        cols[i] = json!(format!("spend.{}", cols[i].as_str().unwrap()));
    }
    let schema = &data["native"]
        .as_array()
        .unwrap()
        .iter()
        .find(|v| v[0] == 4)
        .unwrap()[2];
    assert_eq!(&cols, schema);
    assert_eq!(
        a.tool(&json!({"q":"ledger","tokens":512}))["data"][0]["out"][0],
        "ok"
    );
    for (has, debt, present) in [(35, 18, 0), (36, 17, 1), (52, 1, 1), (53, 0, 1)] {
        let x = a.tool(&json!({"call":"quote","args":[22,has,[[17,0],[19,1]]]}));
        assert_eq!(x["data"][0][3], debt);
        assert_eq!(x["data"][0][4], present);
    }
    for take in [0, 1] {
        let v = a.tool(&json!({"q":"quote","take":take,"tokens":112,"remaining":4096}));
        let args = if take == 0 {
            json!({"get":v["ref"],"tokens":384})
        } else {
            v["next"].clone()
        };
        assert_eq!(a.tool(&args)["data"][0]["out"][4], "spend.is_some");
    }
}

#[test]
fn typed_examples_are_executable_after_compile_and_restore() {
    let mut forms = vec![];
    for c in 0..=3 {
        for op in ["div", "rem"] {
            forms.push(json!([["arg", 0], ["const", c], ["sub", 0, 1], [op, 0, 2]]));
        }
        forms.push(json!([["arg", 0], ["const", c], ["sub", 0, 1]]));
        forms.push(json!([["arg", 0], ["const", c], ["sub", 1, 0]]));
    }
    for op in ["add", "mul"] {
        forms.push(json!([["arg", 0], ["const", u64::MAX], [op, 0, 1]]));
    }
    for op in ["div", "rem"] {
        forms.push(json!([["arg", 0], ["const", 0], [op, 0, 1]]));
    }
    forms.push(json!([
        ["arg", 0],
        ["arg", 1],
        ["sub", 0, 1],
        ["div", 0, 2]
    ]));
    let mut cases = [0; 2];
    for f in forms {
        for bit in [false, true] {
            let mut graph = f.clone();
            if bit {
                let cells = graph.as_array_mut().unwrap();
                cells.push(json!(["ge", cells.len() - 1, 0]));
            }
            let mut first = Agent::open(None).unwrap();
            let built = first.tool(&json!({"call":"compile","args":graph}));
            let mut second = Agent::open(None).unwrap();
            let image = first.program_image(1).unwrap();
            let restored = second.load_program(&image).unwrap();
            let v = second.tool(&json!({"get":restored}));
            assert_eq!(built["data"], v["data"]);
            let next = &built["data"][0]["next"];
            let run = next["call"] == "run";
            cases[run as usize] += 1;
            for agent in [&mut first, &mut second] {
                assert!(agent.tool(next)["data"].is_array());
                for name in ["check", "run"] {
                    let res = agent.tool(&json!({"q":name,"tokens":512}));
                    let help = &res["data"][0];
                    if run {
                        assert_eq!(help["basis"], "self");
                        let example = &help["example"];
                        let result = agent.tool(example);
                        if name == "check" {
                            assert_eq!(example["args"][0][1].is_boolean(), bit);
                            assert_eq!(result["data"][0]["ok"], true);
                        } else {
                            assert_eq!(example, next);
                            assert!(result["data"].is_array());
                        }
                    } else {
                        assert!(help.get("example").is_none());
                        assert_eq!(help["next"], *next);
                        assert_eq!(help["requires"], "inputs");
                        assert_eq!(help["output"], if bit { "bool" } else { "u64" });
                    }
                }
                if graph[1][0] == "arg" {
                    assert!(!run);
                    assert!(
                        agent.tool(&json!({"call":"run","ref":1,"args":[[2,1]]}))["data"]
                            .is_array()
                    );
                }
            }
        }
    }
    assert_eq!(cases, [16, 26]);
}

#[test]
fn example_basis_and_empty_input() {
    let mut a = Agent::open(None).unwrap();
    let learned = a.tool(&json!({"call":"learn","args":[[[3],9],[[4],16],[[5],25]]}));
    assert_eq!(learned["data"][0]["next"]["args"], json!([[3]]));
    assert_eq!(a.tool(&json!({"q":"check"}))["data"][0]["basis"], "example");
    let v = a.tool(&json!({"call":"compile","args":[["const",0],["div",0,0]]}));
    assert_eq!(v["fault"], "arithmetic");
    use sha2::{Digest, Sha256};
    let mut bin = vec![53, 1, 0, 2, 0, 128, 38, 0, 0];
    bin.extend(Sha256::digest(&bin));
    let id = a.load_program(&bin).unwrap();
    let v = a.tool(&json!({"get":id}));
    assert_eq!(v["data"][0]["next"]["call"], "focus");
    let v = a.tool(&json!({"call":"compile","args":[["const",1],["eq",0,0]]}));
    assert_eq!(v["data"][0]["next"]["args"], json!([[]]));
    assert_eq!(
        a.tool(&json!({"q":"check"}))["data"][0]["example"]["args"],
        json!([[[], true]])
    );
}

#[test]
fn empty_command_search_offers_direct_graph_lookups_without_dispatch() {
    let mut agent = Agent::open(None).unwrap();
    for name in ["delivery", "reads", "DELIVERY_LOOKUP"] {
        let reply = agent.tool(&json!({"q":name,"tokens":188,"remaining":3000,"reserve":400}));
        assert!(reply["n"].as_u64().unwrap_or(0) > 0, "{name} {reply}");
        let mut follow = reply["data"][0].clone();
        assert_eq!(follow["call"], "find");
        assert_eq!(follow["args"][0], 1);
        follow["tokens"] = 384.into();
        let found = agent.tool(&follow);
        assert_eq!(found["data"][0][1], follow["args"][1]);
        if name == "DELIVERY_LOOKUP" {
            let request = &found["data"][1]["try"];
            let args = &request["args"];
            let one = agent.tool(request);
            assert_eq!(one["data"][0][0], 70, "{one}");
            assert_eq!(one["data"][0][2], args[2][0]);
        }
    }
    for term in ["nonexistentFeature952", "  ", "a b c d e f g h i"] {
        assert_eq!(
            agent.tool(&json!({"q":term,"remaining":4096}))["n"],
            0,
            "{term}"
        );
    }
    let known = agent.tool(&json!({"q":"quote","remaining":4096,"tokens":512}));
    assert_eq!(known["n"], 1);
    assert_eq!(known["data"][0]["out"][4], "spend.is_some");
}
