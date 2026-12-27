use super::*;
use std::io::{BufRead, BufReader, Read, Write};
use std::process::{Child, ChildStdout, Stdio};

pub(in crate::native) mod positions;

const ACTORS: [&str; 5] = ["", "ann", "bob", "cat", "judy"];
const ORDERS: [&str; 4] = ["own", "n.t", "n.t", "c"];
const NEEDS: &str = "need n by ann wants summary\nproduct t by cat gives table cost=10\nproduct s by bob takes table gives summary cost=10\n";
const NAME: &str = "offer n.s ann 10 bob\n";

fn ledger(prior: bool) -> String {
    let h = hash(&[255]);
    let base = format!(
        "deposit ann 1000\ndeposit bob 1000\ndeposit cat 500\njudge judy\noffer n.t ann 10 sha256-{h}\nprove n.t cat ff\noffer own bob 10 sha256-{h}\nreuse own cat n.t\noffer c ann 10 cat\nclaim c cat 78\ndispute c ann\n"
    );
    base + if prior { NAME } else { "" }
}

struct SessionWire {
    child: Child,
    input: BufReader<ChildStdout>,
    version: &'static str,
    calls: usize,
}

impl Drop for SessionWire {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl SessionWire {
    fn open(dir: &Path, bin: &Path, actor: usize, version: &'static str) -> Result<Self> {
        let mut cmd = Command::new(bin);
        cmd.arg(dir).arg("mcp");
        if actor > 0 {
            cmd.args(["--as", ACTORS[actor]]);
        }
        let mut child = cmd
            .env_clear()
            .env("PATH", "/usr/bin:/bin")
            .env("LC_ALL", "C")
            .env("HOME", dir)
            .env("TMPDIR", dir)
            .env("LINES_CACHE", dir.join("cache"))
            .env("LINES_KEYS", dir.join("keys"))
            .current_dir(dir)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()?;
        let input = BufReader::new(child.stdout.take().ok_or("retained_stdout")?);
        let mut wire = Self {
            child,
            input,
            version,
            calls: 0,
        };
        if version == PROTOCOLS[0] {
            let init = json!({"jsonrpc":"2.0","id":"init","method":"initialize","params":{
                "protocolVersion":version,"capabilities":{},"clientInfo":{"name":"zyme","version":"1"}}});
            if wire.exchange(&init)?["protocolVersion"] != version {
                return Err("retained_protocol".into());
            }
            wire.write(&json!({"jsonrpc":"2.0","method":"notifications/initialized"}))?;
        }
        Ok(wire)
    }

    fn write(&mut self, q: &Value) -> Result<()> {
        let w = self.child.stdin.as_mut().ok_or("retained_stdin")?;
        serde_json::to_writer(&mut *w, q)?;
        w.write_all(b"\n")?;
        w.flush()?;
        Ok(())
    }

    fn exchange(&mut self, q: &Value) -> Result<Value> {
        self.write(q)?;
        let mut buf = Vec::new();
        self.input.by_ref().take(1 << 18).read_until(10, &mut buf)?;
        let mut answer = crate::record::record(buf.strip_suffix(b"\n").ok_or("retained_lf")?)?;
        let result = &answer["result"];
        if answer["id"] != q["id"]
            || answer["jsonrpc"] != "2.0"
            || answer.get("error").is_some()
            || !result.is_object()
            || (self.version == PROTOCOLS[1] && result["resultType"] != "complete")
        {
            return Err("retained_envelope".into());
        }
        Ok(answer["result"].take())
    }

    fn call(&mut self, method: &str, args: Value) -> Result<Value> {
        let plan = expected(self.version, method, json!({}));
        let q = plans::call(&self.calls.to_string(), &plan, args);
        let mut result = self.exchange(&q)?;
        self.calls += 1;
        let text = result["content"][0]["text"]
            .as_str()
            .ok_or("retained_message")?;
        let value = &result["structuredContent"];
        if !value.is_object()
            || crate::record::record(text.as_bytes())? != *value
            || (result["isError"] == true) != (value["refusal"] == "not_paid")
        {
            return Err(format!("retained_call/{method}").into());
        }
        Ok(result["structuredContent"].take())
    }

    fn page(&mut self, revision: &str, phase: &str) -> Result<(String, Value)> {
        let mut args = json!({"ids":ORDERS,"revision":revision,"original":true,"same_text":true});
        let reads = self.call("reads", args.clone())?;
        let pin = reads["revision"]
            .as_str()
            .filter(|s| s.starts_with("snapshot-"))
            .ok_or("retained_revision")?;
        if revision != "snapshot" && pin != revision {
            return Err("retained_pin".into());
        }
        args["revision"] = json!(pin);
        args["include_text"] = true.into();
        let claims = self.call("claims", args)?;
        if claims["revision"] != pin
            || reads["items"].as_array().map(Vec::len) != Some(4)
            || claims["items"].as_array().map(Vec::len) != Some(4)
        {
            return Err("retained_rows".into());
        }
        let mut view = vec![];
        for (i, id) in ORDERS.iter().enumerate() {
            let c = &claims["items"][i];
            let item = &reads["items"][i];
            if c["claim"] != *id
                || c["by"] != "cat"
                || c["payer"] != if i == 0 { "bob" } else { "ann" }
                || c["phase"] != if i < 3 { "paid" } else { phase }
                || c["text"] != *item
            {
                return Err(format!("retained_row/{i}").into());
            }
            let raw = if i < 3 { &[255u8][..] } else { b"x" };
            if item == &json!({"withheld":"not_paid","bytes":1,"sha256":hash(raw)}) {
                view.push(Value::Null)
            } else {
                view.push(item.clone());
            }
        }
        Ok((pin.to_owned(), Value::Array(view)))
    }
}

pub(in crate::native) struct Observation {
    pub host: [usize; 4],
    pub prior: bool,
    pub live: bool,
    pub first: Value,
    pub kept: Value,
    pub last: Value,
    pub single: usize,
}
fn observe(
    bin: &Path,
    actor: usize,
    prior: bool,
    live: bool,
    proto: usize,
    session: usize,
) -> Result<(Value, Observation)> {
    let root = temp()?;
    let dir = &root.0;
    let file = dir.join("market.deals");
    let needs = dir.join("market.needs");
    let mut data = ledger(prior);
    fs::write(&file, &data)?;
    fs::write(&needs, NEEDS)?;
    let mut rpc = SessionWire::open(dir, bin, actor, PROTOCOLS[proto])?;
    let (pin, first) = rpc.page("snapshot", "disputed")?;
    let suffix = match (prior, live) {
        (true, false) => "cancel n.s ann\n",
        (false, true) => NAME,
        _ => "",
    }
    .to_owned()
        + "refute c judy\n";
    let start = hash(data.as_bytes());
    fs::OpenOptions::new()
        .append(true)
        .open(&file)?
        .write_all(suffix.as_bytes())?;
    data += &suffix;
    let (_, kept) = rpc.page(&pin, "disputed")?;
    let (tip, last) = rpc.page("snapshot", "refuted")?;
    let one = rpc.call("read", json!({"id":"n.t","original":true}))?;
    if pin == tip || fs::read(&file)? != data.as_bytes() || fs::read(&needs)? != NEEDS.as_bytes() {
        return Err("retained_mutation".into());
    }
    let target = actor == 1 || actor == 3;
    let oracle = |named: bool| {
        let source = target || (actor == 2 && named);
        let own = actor == 2 || actor == 3;
        let bin = json!({"hex":"ff"});
        json!([
            own.then_some(&bin),
            source.then(|| if own { json!(0) } else { bin.clone() }),
            source.then_some(usize::from(!own)),
            target.then_some("x")
        ])
    };
    if first != oracle(prior)
        || kept != oracle(prior && live)
        || last != oracle(live)
        || if target || actor == 2 && live {
            one != json!({"value":{"hex":"ff"}})
        } else {
            one["refusal"] != "not_paid"
                || one["bytes"] != 1
                || one["sha256"] != hash(&[255])
                || one.get("value").is_some()
        }
    {
        return Err(format!("retained_visibility/{actor}/{prior}/{live}").into());
    }
    let host = [1, session, actor, 1];
    let row = json!([
        proto,
        host,
        prior,
        live,
        start,
        hash(data.as_bytes()),
        first,
        kept,
        last,
        hash(&serde_json::to_vec(&one)?),
        rpc.calls
    ]);
    drop(rpc.child.stdin.take());
    let mut end = [0u8];
    if rpc.input.read(&mut end)? != 0 || !rpc.child.wait()?.success() {
        return Err("retained_exit".into());
    }
    Ok((
        row,
        Observation {
            host,
            prior,
            live,
            first,
            kept,
            last,
            single: width(&one),
        },
    ))
}

pub(in crate::native) fn capture() -> Result<(Value, Vec<Observation>)> {
    let bin = PathBuf::from(std::env::var_os("WTN").ok_or("wtn_bin")?).canonicalize()?;
    let mut rows = Vec::new();
    let mut observed = Vec::new();
    for proto in 0..PROTOCOLS.len() {
        for (actor, prior, live) in [
            (2, false, false),
            (2, false, true),
            (2, true, false),
            (2, true, true),
            (1, true, false),
            (3, true, false),
            (4, true, false),
            (0, true, false),
        ] {
            let (row, o) = observe(&bin, actor, prior, live, proto, rows.len() + 1)?;
            rows.push(row);
            observed.push(o);
        }
    }
    let calls: usize = rows.iter().map(|r| r[10].as_u64().unwrap() as usize).sum();
    Ok((
        json!({"digest":hash(&frames(&rows)?),"needs":hash(NEEDS.as_bytes()),"sessions":rows.len(),
        "actors":ACTORS.len(),"calls":calls,"protocols":PROTOCOLS,"dispatch":false,"authority":[]}),
        observed,
    ))
}
