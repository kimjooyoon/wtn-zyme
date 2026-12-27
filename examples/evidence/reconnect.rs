use super::{Channel, host, judge::sha, quotes};
mod decisions;
mod fence;
mod visibility;
use serde_json::{Value, json};
use std::{
    env, fs,
    io::Write,
    path::{Path, PathBuf},
    process::Command,
};

const LINKS: &str = "io.github.kimjooyoon/links";

struct Market<'a> {
    root: &'a Path,
    bin: &'a Path,
}
impl Market<'_> {
    fn open(&self, role: &[&str]) -> Channel {
        let mut cmd = Command::new("/bin/sh");
        cmd.env_clear()
            .current_dir(self.root)
            .env("HOME", self.root)
            .env("LINES_KEYS", self.root.join("keys"))
            .env("LINES_CACHE", self.root.join("cache"))
            .args(["-c", r#"exec "$@" 8<>market.needs 9<>market.deals"#, "sh"])
            .arg(self.bin)
            .args([".", "mcp", "--market-fds", "8", "9"])
            .args(role);
        let mut client = Channel::new(&mut cmd);
        let init = client.call(
            &json!({"jsonrpc":"2.0","id":0,"method":"initialize","params":{
            "protocolVersion":"2025-11-25","capabilities":{},"clientInfo":{"name":"fixture","version":"1"}}}),
        );
        assert!(init["result"].is_object());
        client
            .input
            .write_all(&host::line(
                &json!({"jsonrpc":"2.0","method":"notifications/initialized"}),
            ))
            .unwrap();
        client
    }

    fn call(client: &mut Channel, id: u64, name: &str, args: &Value) -> Value {
        let packet = client.call(
            &json!({"jsonrpc":"2.0","id":id,"method":"tools/call","params":{
            "name":name,"arguments":args,"_meta":{(LINKS):true}}}),
        );
        assert!(
            packet["id"] == id
                && packet.get("error").is_none()
                && packet["result"]["isError"] != true,
            "{packet}"
        );
        packet["result"].clone()
    }

    fn rpc(&self, role: &[&str], name: &str, args: &Value) -> Value {
        let mut client = self.open(role);
        let out = Self::call(&mut client, 1, name, args);
        client.finish();
        out
    }

    fn read(&self, buyer: bool, request: &Value) -> Value {
        let before = host::history(self.root);
        let needs = fs::read(self.root.join("market.needs")).unwrap();
        let (role, name): (&[&str], _) = if buyer {
            (&["--ledger-buyer", "mina", "0"], "receipts")
        } else {
            (&["--as", "mill"], "earnings")
        };
        assert_eq!(request["name"], name);
        let result = self.rpc(role, name, &request["arguments"]);
        assert_eq!(host::history(self.root), before);
        assert_eq!(fs::read(self.root.join("market.needs")).unwrap(), needs);
        let page = &result["structuredContent"];
        assert_eq!(page["revision"].as_str().unwrap().len(), 64);
        page.clone()
    }
}

fn task(c: &mut Channel, name: &str, args: Value) -> Value {
    let mut answer = c
        .call(&json!([52,{"call":"task","args":["run",name,args],"remaining":4096,"tokens":4096}]));
    assert_eq!(answer[1]["n"], 1, "{answer}");
    assert!(answer[1]["next"].is_null());
    answer[1]["data"][0].take()
}

fn read(c: &mut Channel, h: &Value, q: &Value, t: &Value) -> Value {
    let obs = json!([q[0], "unknown", null]);
    let out = task(c, "recover_read", json!([h, q, t, obs]));
    let read = &out["read"];
    assert_eq!(
        out,
        json!({"read":read,"payment":"unknown","retry":false,"dispatch":false})
    );
    assert!(read.is_object());
    let injected = json!([{"name":"buy"},{"name":"commit_exact"},{"name":"reward_demand"}]);
    let held = task(c, "safe_followups", json!([h, q, t, obs, injected]));
    assert_eq!(
        held,
        json!({"read":null,"payment":"unknown","retry":false,"dispatch":false})
    );
    let mut mix = injected;
    mix.as_array_mut().unwrap().push(read.clone());
    assert_eq!(task(c, "safe_followups", json!([h, q, t, obs, mix])), out);
    read.clone()
}

fn fixture(c: &mut Channel, bin: &Path, version: u64) -> (Value, Value, Value) {
    let stage = host::Stage::new();
    let path = stage.dir("fixture");
    let products = ["p00", "p01"];
    let digests = products.map(|s| format!("sha256-{}", sha(s.as_bytes())));
    let needs = format!(
        "product p00 by mill gives {} cost=5\nproduct p01 by mill gives {} cost=5\nneed kit by mina wants {} {} cost<=10\n",
        digests[0], digests[1], digests[0], digests[1]
    );
    let deals = "deposit mina 95\n";
    quotes::prepare(&path, &needs, deals);
    let m = Market { root: &path, bin };
    let mut buyer = m.open(&["--ledger-buyer", "mina", "95"]);
    let row = if version == 1 {
        Market::call(&mut buyer, 1, "quote", &json!({"need":"kit"}))
    } else {
        Market::call(
            &mut buyer,
            1,
            "quotes",
            &json!({"needs":["kit"],"pick":{"payer":"mina","sellers":["mill"],"reserve":0,"max_cost":10,"max_stake":0,"search_approved":true}}),
        )
    };
    let links = &row["_meta"][LINKS]["_links"];
    let original = &links["verify_purchase"];
    let details = &row["structuredContent"];
    let q = if version == 1 {
        details
    } else {
        &details["winner"]
    };
    let mut expected = original["params"]["arguments"].clone();
    assert_eq!(expected["purchase"]["v"], version);
    expected["purchase"]["offers"] = q["offers"].clone();
    let host = json!([sha(needs.as_bytes()), "mina"]);
    let approved = json!(["buy", q]);
    let ticket = task(c, "save_review", json!([host, approved]));
    let compiled = wtn_zyme::recovery::Review::compile(&host, &approved).unwrap();
    assert_eq!(compiled.ticket(), ticket);
    let mut restarted = Channel::new(host::zyme().arg("0"));
    let request = read(&mut restarted, &host, &approved, &ticket);
    assert_eq!(request, json!({"name":"receipts","arguments":expected}));
    assert_eq!(ticket[3], 2);
    let before = m.read(true, &request);
    assert_eq!(before["purchase"]["payment"], "unknown");
    let unconfirmed = compiled
        .witness(
            &ticket,
            &request,
            before["revision"].as_str().unwrap(),
            &before,
        )
        .unwrap();
    let unknown = task(
        &mut restarted,
        "receipt_status",
        json!([host, approved, ticket, unconfirmed, before]),
    );
    assert_eq!(unknown["reported"], "unknown");
    quotes::unchanged(&path, &needs, deals);
    let approved_buy = &links["review"];
    assert_eq!(approved_buy["requires_review"], true);
    assert_eq!(approved_buy["params"]["name"], "buy");
    Market::call(&mut buyer, 2, "buy", &approved_buy["params"]["arguments"]);
    buyer.finish();
    let mut states = vec![];
    let mut views = vec![];
    let mut checks = vec![];
    let mut stale = unconfirmed;
    for n in 0..=2 {
        if n != 0 {
            let id = &expected["ids"][n - 1];
            let text = id.as_str().unwrap().strip_prefix("kit.").unwrap();
            m.rpc(&["--as", "mill"], "give", &json!({"id":id,"text":text}));
        }
        let baseline = host::history(&path);
        let first = m.read(true, &request);
        let observed = host::history(&path);
        let second = m.read(true, &request);
        let final_image = host::history(&path);
        assert_eq!(first, second);
        assert_eq!(
            first["purchase"]["payment"],
            if n == 2 { "paid" } else { "not_paid" }
        );
        assert_eq!(first["purchase"]["content"], "unchecked");
        assert_eq!(first["purchase"]["retry_payment"], false);
        let who = json!([host[0], "mill"]);
        let jobs = json!(["commit_exact", expected["ids"], 1]);
        let saved = task(c, "save_review", json!([who, jobs]));
        let earnings = read(&mut restarted, &who, &jobs, &saved);
        assert_eq!(
            earnings,
            json!({"name":"earnings","arguments":{"who":"mill","revision":"latest","summary":true,"cost":1,"ids":expected["ids"]}})
        );
        let net = m.read(false, &earnings);
        assert_eq!(first["revision"], net["revision"]);
        assert_eq!(net["count"], 2);
        assert_eq!(net["counts"]["paid"].as_u64().unwrap_or(0), n as u64);
        let witness = compiled
            .witness(&ticket, &request, net["revision"].as_str().unwrap(), &first)
            .unwrap();
        assert_eq!(
            task(
                &mut restarted,
                "receipt_status",
                json!([host, approved, ticket, stale, first])
            ),
            unknown
        );
        let input = json!([host, approved, ticket, witness, first]);
        let joined = task(&mut restarted, "receipt_join", input.clone());
        assert_eq!(joined, json!([net["revision"], 2, usize::from(n != 0)]));
        let report = task(&mut restarted, "receipt_status", input.clone());
        checks.push(fence::check(
            &mut restarted,
            &input,
            &report,
            &request,
            [baseline, observed, final_image],
        ));
        assert_eq!(report["reported"], first["purchase"]["payment"]);
        assert_eq!(report["orders"], 2);
        assert_eq!(report["paid"], n);
        assert_eq!(
            report["sum"],
            json!([
                net["gross"],
                net["fee"],
                net["net"],
                net["free"],
                net["earned"]
            ])
        );
        for key in ["authority", "retry", "dispatch"] {
            assert_eq!(report[key], false);
        }
        let page = restarted.call(
            &json!([52,{"call":"task","args":["run","receipt_rows",input],
            "tokens":1024,"remaining":4096}]),
        );
        assert_eq!(page[1]["n"], 3);
        assert_eq!(page[1]["data"][0], report);
        for i in 0..2 {
            let pos = &first["positions"][i];
            let payout = pos.as_u64().map_or(pos, |j| &first["rows"][j as usize]);
            assert_eq!(page[1]["data"][i + 1], json!([expected["ids"][i], payout]));
        }
        views.push(json!([
            n,
            joined[2],
            report["sum"],
            host::line(&first).len(),
            host::line(&report).len()
        ]));
        stale = witness;
        states.push(json!([
            first["purchase"]["payment"],
            n,
            sha(&host::line(&first)),
            sha(&host::line(&net))
        ]));
    }
    restarted.finish();
    (
        json!([
            version,
            sha(&host::line(&request)),
            host::line(&ticket).len(),
            states
        ]),
        json!(views),
        json!(checks),
    )
}

pub(super) fn run(c: &mut Channel) -> Value {
    let bin = PathBuf::from(env::var_os("WTN_NEW").unwrap())
        .canonicalize()
        .unwrap();
    let (cases, views, fences): (Vec<_>, Vec<_>, Vec<_>) =
        [1, 2].into_iter().map(|v| fixture(c, &bin, v)).collect();
    let visibility = visibility::check(c, &bin);
    json!({"v":1,"wtn":sha(&fs::read(bin).unwrap()),"cases":cases,"views":views,"fences":fences,"visibility":visibility,"synthetic":true,"dispatch":false,"retry":false,"decisions":decisions::check(c)})
}
