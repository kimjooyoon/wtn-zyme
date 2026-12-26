mod page;
mod quote;
use serde_json::Value;
use std::sync::OnceLock;

const SPEC: &[u8] = include_bytes!("spec.json");

fn message(id: usize, values: &[&str]) -> String {
    static SET: OnceLock<Vec<String>> = OnceLock::new();
    let templates = SET.get_or_init(|| {
        let items: Value = serde_json::from_slice(SPEC).unwrap();
        let arrays: Vec<Vec<u8>> = serde_json::from_value(items["errors"].clone()).unwrap();
        arrays
            .into_iter()
            .map(|v| String::from_utf8(v).unwrap())
            .collect()
    });
    let mut pieces = templates[id].split("{}");
    let mut result = pieces.next().unwrap_or_default().to_owned();
    for value in values {
        result.push_str(value);
        result.push_str(pieces.next().unwrap_or_default())
    }
    result
}

mod host {
    include!("../src/bin/then.rs");
    use super::{SPEC, quote::Order};
    use serde::Deserialize;

    type Templates = Vec<(u8, u8, Vec<u8>, Value, [u8; 32])>;
    type Raw = (u8, Vec<u64>, Vec<Vec<u8>>);
    type Frame = (u8, u8, Vec<u8>, Vec<Raw>);
    type R<T> = Result<T, Fault>;

    enum Ticket {
        Any,
        Known(String),
        Saved(usize),
    }

    enum Call {
        Entry(String),
        List(String),
        Read(&'static str, String),
        Lookup(&'static str, String),
        Quote(String),
        Buy(String, Ticket),
    }

    fn table() -> &'static Templates {
        static BANK: std::sync::OnceLock<Templates> = std::sync::OnceLock::new();
        BANK.get_or_init(|| {
            let doc: Value = serde_json::from_str(include_str!("../delivery.json")).unwrap();
            serde_json::from_value(doc["templates"].clone()).unwrap()
        })
    }

    pub(super) fn attest(agent: &mut Agent, ledger: &Ledger, row: &str) -> Result<(), String> {
        let fields: Vec<&str> = row.split(' ').collect();
        let ["offer", id, payer, amount, seller, tail @ ..] = fields.as_slice() else {
            return Err(String::new());
        };
        let cost = amount.parse::<u64>().map_err(|_| String::new())?;
        let words = [id, payer, seller]
            .map(|name| name.as_bytes().to_vec())
            .into();
        let mut generated =
            entry(agent, table(), 4, &[1, cost], words).map_err(|_| String::new())?;
        match tail {
            [] => (),
            [key] => {
                generated.push(' ');
                generated.push_str(ledger.proof(key)?)
            }
            _ => return Err(String::new()),
        }
        if generated == row {
            Ok(())
        } else {
            Err(String::new())
        }
    }

    fn entry(
        agent: &mut Agent,
        table: &Templates,
        op: u8,
        numbers: &[u64],
        words: Vec<Vec<u8>>,
    ) -> R<String> {
        let (&v, values) = numbers.split_first().ok_or((26, 0))?;
        let (_, _, types, program, pin) = table
            .iter()
            .find(|t| t.0 == op && t.1 as u64 == v)
            .ok_or((26, 0))?;
        let mut args = Vec::new();
        let mut amounts = values.iter();
        let mut parts = words.into_iter();
        for ty in types {
            let field = if *ty == 0 {
                json!(amounts.next().ok_or((26, 0))?)
            } else {
                let item = parts.next().ok_or((26, 0))?;
                if op == 7 && (std::str::from_utf8(&item).is_err() || item.starts_with(b"\0asm")) {
                    return Err((26, 0));
                }
                json!(item)
            };
            args.push(field);
        }
        if amounts.next().is_some() || parts.next().is_some() {
            return Err((26, 0));
        }
        let mut reply = agent.request(&json!([46, lines::to_hex(pin), program, args]))?;
        let raw: Vec<u8> = serde_json::from_value(reply[1].take()).map_err(|_| (27, 0))?;
        let mut text = String::from_utf8(raw).map_err(|_| (27, 0))?;
        if text.pop() != Some('\n') || text.contains('\n') {
            return Err((27, 0));
        }
        Ok(text)
    }

    fn names(items: Vec<Vec<u8>>) -> R<Vec<String>> {
        if items.len() > 256 {
            return Err((4, 0));
        }
        items
            .into_iter()
            .map(|raw| {
                let name = String::from_utf8(raw).map_err(|_| (27, 0))?;
                if name.is_empty() || lines::events::name(&name, 500).is_err() {
                    return Err((27, 0));
                }
                Ok(name)
            })
            .collect()
    }

    fn declaration(op: u8, nums: &[u64], parts: Vec<Vec<u8>>) -> R<String> {
        let fields = names(parts)?;
        let [id, by, goods @ ..] = fields.as_slice() else {
            return Err((26, 0));
        };
        if by.len() > 100 {
            return Err((27, 0));
        }
        if op == 68 && goods.is_empty() && nums.is_empty() {
            return Ok(format!("retract {id} by {by}"));
        }
        let (kind, before, after, amount, suffix) = match (op, nums) {
            (64, [cost, k]) => ("product", "takes", "gives", *k, format!(" cost={cost}")),
            (65, [k, cap, liked, days]) => {
                let mut extra = String::new();
                for (key, value) in [("cost<=", cap), ("liked=", liked), ("every=", days)] {
                    if *value != u64::MAX {
                        extra.push_str(&format!(" {key}{value}"))
                    }
                }
                ("need", "has", "wants", *k, extra)
            }
            _ => return Err((26, 0)),
        };
        if amount >= goods.len() as u64 {
            return Err((26, 0));
        }
        let (inputs, outputs) = goods.split_at(amount as usize);
        let mut line = format!("{kind} {id} by {by}");
        if !inputs.is_empty() {
            line.push_str(&format!(" {before} {}", inputs.join(" ")))
        }
        line.push_str(&format!(" {after} {}{suffix}", outputs.join(" ")));
        Ok(line)
    }

    fn decode(data: &[u8], agent: &mut Agent) -> R<Vec<(u64, Call)>> {
        let (header, body) = data.split_first_chunk::<4>().ok_or((27, 0))?;
        if u32::from_le_bytes(*header) as usize != body.len() {
            return Err((27, 0));
        }
        let mut de = rmp_serde::Deserializer::new(io::Cursor::new(body));
        let (request, version, pin, steps): Frame =
            Deserialize::deserialize(&mut de).map_err(|_| (27, 0))?;
        if de.position() != body.len() as u64
            || request != 3
            || version != 4
            || lines::to_hex(&pin) != deals::hash(SPEC)
        {
            return Err((31, 0));
        }
        if !(1..=MAX).contains(&steps.len()) {
            return Err((4, 0));
        }
        let templates = table();
        let mut checked = Vec::new();
        let mut room = LIMIT;
        for (i, (tag, n, mut words)) in steps.into_iter().enumerate() {
            let op = tag & 127;
            let call = match op {
                0..=18 => Call::Entry(entry(agent, templates, op, &n, words)?),
                32..=41 if n.is_empty() => {
                    let (verb, args) = read_args(((op - 32) as usize, words))?;
                    Call::Read(verb, args)
                }
                64 | 65 | 68 => Call::List(declaration(op, &n, words)?),
                66 if n.is_empty() && words.len() == 1 => Call::Quote(names(words)?.remove(0)),
                67 => {
                    let saved = match n.as_slice() {
                        [] => Ticket::Any,
                        [0] if words.len() == 2 && words[1].len() == 32 => {
                            Ticket::Known(lines::to_hex(&words.remove(1)))
                        }
                        [1, j] if *j < i as u64 => Ticket::Saved(*j as usize),
                        _ => return Err((26, i)),
                    };
                    if words.len() != 1 {
                        return Err((26, i));
                    }
                    let need = names(words)?.remove(0);
                    if let Ticket::Saved(index) = saved
                        && !matches!(&checked[index],(_,Call::Quote(origin)) if origin==&need)
                    {
                        return Err((23, i));
                    }
                    Call::Buy(need, saved)
                }
                69 if n.is_empty() && !words.is_empty() => {
                    Call::Lookup("find", names(words)?.join(" "))
                }
                70 if n.is_empty() && words.is_empty() => Call::Lookup("gaps", String::new()),
                _ => return Err((26, i)),
            };
            let size = match &call {
                Call::Entry(s)
                | Call::List(s)
                | Call::Read(_, s)
                | Call::Lookup(_, s)
                | Call::Quote(s)
                | Call::Buy(s, _) => s.len(),
            };
            room = room.checked_sub(size + 1).ok_or((4, i))?;
            checked.push((u64::from(tag >> 7), call));
        }
        Ok(checked)
    }

    struct Market {
        deals: Store<Ledger>,
        needs: Store<needs::Document>,
        near: [String; 4],
        tickets: Vec<Option<String>>,
    }

    impl Market {
        fn open(n: usize, settings: &Value) -> R<Self> {
            let parts: Vec<Vec<u8>> =
                serde_json::from_value(settings["near"].clone()).map_err(|_| (27, 0))?;
            let near = parts
                .into_iter()
                .map(String::from_utf8)
                .collect::<Result<Vec<_>, _>>()
                .map_err(|_| (27, 0))?
                .try_into()
                .map_err(|_| (27, 0))?;
            let deals = fresh()?;
            let root = env::current_dir().map_err(|_| (11, 0))?;
            let path = root.join("market.needs");
            let needs = Store::with_keys(path.to_str().ok_or((11, 0))?, root.join("keys"))
                .with_cache(root.join("cache"));
            Ok(Self {
                deals,
                needs,
                near,
                tickets: vec![None; n],
            })
        }

        fn perform(
            &mut self,
            agent: &mut Agent,
            index: usize,
            call: Call,
        ) -> Result<String, String> {
            match call {
                Call::Entry(line) => submit(&mut self.deals, &line, &self.near),
                Call::Read(name, q) => TOOL.data(&mut self.deals, name, &q),
                Call::Lookup(name, q) => needs::TOOL.data(&mut self.needs, name, &q),
                Call::List(line) => {
                    let suggestions = self.needs.read()?.misnamed(&line);
                    let n = self.needs.add(&line)?;
                    let mut receipt = json!({"added":n});
                    if !suggestions.is_empty() {
                        receipt["hints"] = Value::Array(
                            suggestions
                                .into_iter()
                                .map(|(word, others)| json!({"others_say":others,"word":word}))
                                .collect(),
                        )
                    }
                    Ok(receipt.to_string())
                }
                Call::Quote(name) => {
                    let doc = self.needs.read()?;
                    let ledger = self.deals.read()?;
                    let value = Order::plan(agent, doc, ledger, &name)?.quote(agent, ledger)?;
                    self.tickets[index] = value["quote_id"].as_str().map(str::to_owned);
                    Ok(value.to_string())
                }
                Call::Buy(name, binding) => {
                    let order = Order::plan(agent, self.needs.read()?, self.deals.read()?, &name)?;
                    let token = match &binding {
                        Ticket::Any => None,
                        Ticket::Known(pin) => Some(pin.as_str()),
                        Ticket::Saved(i) => Some(self.tickets[*i].as_deref().unwrap_or("")),
                    };
                    order.buy(agent, &mut self.deals, token)
                }
            }
        }
    }

    fn run(data: &[u8], out: &mut impl Write) -> R<()> {
        let mut agent = Agent::certified()?;
        let spec: Value = serde_json::from_slice(SPEC).map_err(|_| (27, 0))?;
        let jobs = agent.request(&json!([51]))?;
        if spec["catalog"] != json!([jobs[3][3], jobs[3][4]]) || spec["compose"] != jobs[4][1] {
            return Err((31, 0));
        }
        let settings: Value =
            serde_json::from_str(include_str!("../then.json")).map_err(|_| (27, 0))?;
        let code: Vec<u8> =
            serde_json::from_value(settings["code"].clone()).map_err(|_| (27, 0))?;
        let plan = compile(&code)?;
        let mut guard = plan.kernel()?;
        let calls = decode(data, &mut agent)?;
        let mut market = Market::open(calls.len(), &settings)?;
        let mut last = 0;
        for (i, (cond, action)) in calls.into_iter().enumerate() {
            let receipt = if guard.apply(&[cond, last])?[0] != 0 {
                market.perform(&mut agent, i, action)
            } else {
                Err(json!({"error":"previous_call_failed"}).to_string())
            };
            if receipt
                .as_ref()
                .is_err_and(|r| r.is_empty() || r.starts_with("written but "))
            {
                return Err((21, i));
            }
            last = u64::from(receipt.is_ok());
            writeln!(out, "{}", lines::line(receipt)).map_err(|_| (21, i))?;
        }
        out.flush().map_err(|_| (21, 0))
    }

    pub fn dispatch() -> ExitCode {
        let args = env::args().skip(1).collect::<Vec<_>>();
        if args == ["52"] {
            return super::page::serve();
        }
        if args == ["3", "1"] {
            return main();
        }
        if args != ["3"] {
            return ExitCode::from(12);
        }
        let mut input = Vec::new();
        if io::stdin()
            .take(LIMIT as u64)
            .read_to_end(&mut input)
            .is_err()
            || input.len() >= LIMIT
        {
            return ExitCode::from(4);
        }
        match run(&input, &mut io::BufWriter::new(io::stdout().lock())) {
            Ok(()) => ExitCode::SUCCESS,
            Err((e, i)) => {
                eprintln!("[-1,{e},{i}]");
                ExitCode::FAILURE
            }
        }
    }
}

fn main() -> std::process::ExitCode {
    host::dispatch()
}
