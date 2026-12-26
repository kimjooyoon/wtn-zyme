use serde_json::{Value, json};
use std::{env, fs, path::PathBuf};
use wtn_zyme::{Agent, compile};

fn main() {
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let mut agent = Agent::certified().unwrap();
    for (version, path) in [
        (13, "received.json"),
        (14, "received.inspect.json"),
        (15, "received.earn.json"),
        (16, "received.cost.json"),
        (17, "received.edge.json"),
        (18, "received.match.json"),
        (19, "received.reuse.json"),
        (20, "received.pages.json"),
        (21, "received.purchase.json"),
        (22, "received.confirm.json"),
        (24, "received.follow.json"),
        (25, "received.sequence.json"),
    ] {
        println!("cargo:rerun-if-changed={path}");
        let mut spec: Value = serde_json::from_slice(&fs::read(path).unwrap()).unwrap();
        assert_eq!(spec["v"], version);
        let job = spec["dag"].take();
        let product = agent.request(&json!([19, job])).unwrap();
        let bytes: Vec<u8> = serde_json::from_value(product[1].clone()).unwrap();
        let plan = compile(&bytes).unwrap();
        let inputs = spec["fields"].as_array().unwrap().len();
        let outputs = spec["results"].as_array().unwrap().len();
        assert_eq!(product, json!([19, bytes, inputs, [], 0, []]));
        assert_eq!(plan.arity(), inputs);
        assert_eq!(plan.kernel().unwrap().width(), outputs);
        fs::write(out.join(version.to_string()), bytes).unwrap();
    }
}
