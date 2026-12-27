use super::*;
use crate::native::duel::check;
use wtn_zyme::Agent;

const NAMES: [&str; 6] = ["a", "b", "c", "d", "a", "absent"];

pub(in crate::native) struct Page {
    pub at: [usize; 4],
    pub slots: Value,
    pub origins: [usize; 3],
    pub checks: Value,
}

fn original() -> (String, [usize; 3]) {
    let x = hash(b"x");
    let bin = hash(&[255]);
    let mut image =
        format!("deposit ann 1000\ndeposit bob 1000\ndeposit cat 500\noffer a ann 10 sha256-{x}\n");
    let at = image.len();
    image += &format!(
        "prove a cat 78\noffer b bob 10 sha256-{x}\nreuse b cat a\noffer c ann 10 sha256-{bin}\n"
    );
    let other = image.len();
    image += "prove c cat ff\noffer d ann 10 cat\n";
    let open = image.len();
    image += "claim d cat 78\n";
    (image, [at, other, open])
}

fn expected_slots(actor: usize) -> (Value, Value) {
    let a = matches!(actor, 1 | 3);
    let b = matches!(actor, 2 | 3);
    let denied =
        |bytes: &[u8]| json!({"withheld":"not_paid","bytes":bytes.len(),"sha256":hash(bytes)});
    let text = if a { json!("x") } else { denied(b"x") };
    let second = if b {
        if a { json!(0) } else { json!("x") }
    } else {
        denied(b"x")
    };
    let third = if a {
        json!({"hex":"ff"})
    } else {
        denied(&[255])
    };
    let alias = if a { json!(0) } else { denied(b"x") };
    let slots = json!([
        [0, 0, a.then_some(0)],
        [1, 0, b.then_some(usize::from(!a))],
        [2, 0, a.then_some(2)],
        [3, null, a.then_some(0)],
        [0, 0, a.then_some(0)],
        [5, null, null]
    ]);
    (slots, json!([text, second, third, alias, alias]))
}

fn controls(rpc: &mut SessionWire, epoch: usize, visible: bool, rev: &Value) -> Result<Value> {
    let stats = rpc.call("usage", json!({"payer":"ann"}))?;
    check(
        stats
            == json!({"day":epoch-1,"payer":"ann","paid_jobs":2,"gross_rewards":20,"last_paid_day":0}),
        "positions_usage",
    )?;
    let quote=rpc.call("receipts",json!({"ids":["a"],"purchase":{"v":1,"quote_id":"0".repeat(64),"free":0,"offers":["offer a ann 10 cat"]}}))?;
    let purchase = &quote["purchase"];
    check(
        quote["positions"] == json!([0])
            && purchase["payment"] == "unknown"
            && purchase["reason"] == "market_unverified"
            && purchase["retry_payment"] == false
            && purchase["content"] == "unchecked"
            && rev
                == &format!(
                    "snapshot-{}",
                    quote["revision"].as_str().ok_or("positions_pin")?
                ),
        "positions_purchase",
    )?;
    let read = rpc.call("read", json!({"id":"a","original":true}))?;
    check(
        if visible {
            read == json!({"value":"x"})
        } else {
            read["refusal"] == "not_paid"
                && read["sha256"] == hash(b"x")
                && read.get("value").is_none()
        },
        "positions_read",
    )?;
    let mut controls = vec![];
    for name in ["va", "vc"] {
        let run=rpc.call("replay_checks",json!({"id":name,"conditions":[{"name":"want","check":"has x"},{"name":"bad","check":"lacks x"}]}))?;
        let items = &run["items"];
        check(
            run["id"] == name
                && run["body"] == "same"
                && run["retracted"] == false
                && run["reproduced"] == false
                && items.as_array().is_some_and(|s| s.len() == 2),
            "positions_replay",
        )?;
        for i in 0..2 {
            let state = if !visible {
                "withheld"
            } else if name == "vc" {
                "unsupported"
            } else {
                "unrecorded"
            };
            let y = &items[i];
            let pass = if state == "unrecorded" {
                json!(i == 0)
            } else {
                Value::Null
            };
            check(
                y["result"] == state
                    && y.get("local_passes") == Some(&pass)
                    && y["records"] == json!([]),
                "positions_policy",
            )?;
            controls.push(json!([
                y["name"],
                y["result"],
                y["scope"],
                y["local_passes"]
            ]));
        }
    }
    Ok(json!([stats, purchase, controls]))
}

fn run(
    bin: &Path,
    actor: usize,
    protocol: usize,
    session: usize,
    records: &mut Vec<Value>,
    pages: &mut Vec<Page>,
) -> Result<()> {
    let root = temp()?;
    let dir = &root.0;
    let file = dir.join("market.deals");
    let (mut image, origins) = original();
    fs::write(&file, &image)?;
    let needs = format!(
        "provenance va by cat \"wtn-version body={} claim=a\"\nprovenance vc by cat \"wtn-version body={} claim=c\"\n",
        hash(b"x"),
        hash(&[255])
    );
    fs::write(dir.join("market.needs"), &needs)?;
    let mut rpc = SessionWire::open(dir, bin, actor, PROTOCOLS[protocol])?;
    let mut agent = Agent::open(None).map_err(|_| "positions_agent")?;
    let (slots, text) = expected_slots(actor);
    let mut previous = Value::Null;
    for epoch in 1..=2 {
        if epoch == 2 {
            fs::OpenOptions::new()
                .append(true)
                .open(&file)?
                .write_all(b"day\n")?;
            image += "day\n";
        }
        let receipts = rpc.call("receipts", json!({"ids":NAMES,"revision":"snapshot"}))?;
        let pin = &receipts["revision"];
        check(
            pin != &previous
                && receipts["day"] == epoch - 1
                && receipts["positions"] == json!([0, 0, 0, "open", 0, null])
                && receipts["rows"] == json!([[10, 1, 9, 0, 9, 0]]),
            "positions_payout",
        )?;
        let claims=rpc.call("claims",json!({"ids":NAMES,"revision":pin,"include_text":true,"same_text":true,"original":true}))?;
        let reads = rpc.call(
            "reads",
            json!({"ids":&NAMES[..5],"revision":pin,"same_text":true,"original":true}),
        )?;
        check(
            &claims["revision"] == pin && &reads["revision"] == pin && reads["items"] == text,
            "positions_original",
        )?;
        for i in 0..5 {
            let c = &claims["items"][i];
            check(
                c["text"] == text[i]
                    && c["by"] == "cat"
                    && c["payer"] == if i == 1 { "bob" } else { "ann" },
                "positions_claim",
            )?;
        }
        let mut q = json!([64, 111, pin, NAMES, receipts, claims, 4096]);
        let reply = agent.request(&q).map_err(|_| "positions_join")?;
        check(
            reply == json!([64, 111, pin, slots, false]),
            "positions_oracle",
        )?;
        let at = [1, session, actor, epoch];
        let checks = controls(&mut rpc, epoch, slots[0][2].is_number(), pin)?;
        records.push(json!([
            checks,
            protocol,
            at,
            hash(image.as_bytes()),
            q,
            reply,
            reads["items"]
        ]));
        pages.push(Page {
            at,
            slots: reply[3].clone(),
            origins,
            checks,
        });
        q[4]["revision"] = previous;
        check(agent.request(&q).is_err(), "positions_stale")?;
        q[4]["revision"] = pin.clone();
        q[5]["items"][1]["paid"]["earned"] = 10.into();
        check(agent.request(&q).is_err(), "positions_disagree")?;
        previous = pin.clone();
        check(
            fs::read(&file)? == image.as_bytes()
                && fs::read(dir.join("market.needs"))? == needs.as_bytes(),
            "positions_changed",
        )?;
    }
    drop(rpc.child.stdin.take());
    let mut end = [0];
    check(
        rpc.calls == 16 && rpc.input.read(&mut end)? == 0 && rpc.child.wait()?.success(),
        "positions_exit",
    )
}

pub(in crate::native) fn collect() -> Result<(Value, Vec<Page>)> {
    let bin = PathBuf::from(std::env::var_os("WTN").ok_or("wtn_bin")?).canonicalize()?;
    let mut records = vec![];
    let mut pages = vec![];
    for protocol in 0..PROTOCOLS.len() {
        for actor in 0..ACTORS.len() {
            let session = 1 + protocol * ACTORS.len() + actor;
            run(&bin, actor, protocol, session, &mut records, &mut pages)
                .map_err(|e| format!("position/{session}/{e}"))?;
        }
    }
    Ok((
        json!({"digest":hash(&frames(&records)?),"protocols":PROTOCOLS,"actors":ACTORS.len(),
        "pages":pages.len(),"calls":8*pages.len(),"refused":2*pages.len(),"authority":[],"dispatch":false}),
        pages,
    ))
}
