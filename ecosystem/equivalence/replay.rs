use deals::{Ledger, Phase, Place, TOOL};
use lines::Store;
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    env,
    fs::File,
    io::{self, BufRead, Write},
    os::unix::fs::OpenOptionsExt,
};
use wtn_zyme::Agent;

type Query = (usize, Vec<Vec<u8>>);
type Packet = (String, Value, Value, Vec<Query>);

const QUERY: [&str; 13] = [
    "audit",
    "balance",
    "claim",
    "offers",
    "usage",
    "fund",
    "read",
    "rules",
    "settled",
    "phase_totals",
    "phase_counts",
    "phases",
    "funds",
];

fn observe(doc: &Ledger, (op, words): Query) -> Value {
    let words: Vec<_> = words
        .into_iter()
        .map(|w| String::from_utf8(w).unwrap())
        .collect();
    let name = QUERY[op];
    let arg = words.join(" ");
    match name {
        "phase_totals" if !words.is_empty() => json!({"error":"takes_no_argument","name":name}),
        "phase_totals" => json!({"day":doc.day,"counts":doc.phase_totals()}),
        "phase_counts" | "phases" => {
            assert!((1..=32768).contains(&words.len()));
            let mut index = BTreeMap::new();
            let mut counts = BTreeMap::new();
            let mut legend = BTreeMap::new();
            let mut codes = String::new();
            for id in words {
                let label = doc.find(&id).map(|c| c.phase_name());
                if name == "phase_counts" {
                    *counts.entry(label.unwrap_or("missing")).or_insert(0u64) += 1;
                } else {
                    let next = (b'A' + index.len() as u8) as char;
                    let code = *index.entry(label).or_insert(next);
                    legend.insert(code, label);
                    codes.push(code);
                }
            }
            if name == "phase_counts" {
                json!({"day":doc.day,"counts":counts})
            } else {
                json!({"day":doc.day,"codes":codes,"legend":legend})
            }
        }
        _ if words.is_empty() && !matches!(name, "audit" | "offers") => {
            json!({"error":"no_argument","name":name})
        }
        "claim" if doc.find(&arg).is_none() => json!({"error":"no_claim","name":arg}),
        _ => {
            let query = TOOL.questions.iter().find(|q| q.name == name).unwrap();
            (query.answer)(doc, &arg).unwrap_or_else(|e| lines::fault(&e))
        }
    }
}

fn balance(ledger: &Ledger, who: &str) -> u64 {
    ledger.purse(&Place::Person(who.into())).sum()
}

fn commit(store: &mut Store<Ledger>, data: &str) -> Result<Value, String> {
    let (before, revision) = store.read_versioned()?;
    let mut people = BTreeMap::new();
    let mut decision = None;
    if data.lines().count() == 1 {
        let parts = data.split_whitespace().collect::<Vec<_>>();
        if let ["refute" | "clear", id, judge] = parts.as_slice()
            && let Some(c) = before.find(id)
        {
            for name in [*judge, &c.payer, &c.by, &c.disputed_by] {
                people.insert(name.to_owned(), balance(before, name));
            }
            decision = Some((id.to_string(), c.by));
        }
    }
    let added = data.lines().count();
    let (_, reply) = store.add_parts_at_with(&[data], &revision, |doc| {
        let Some((id, by)) = decision else {
            return json!({"added":added});
        };
        let claim = match doc.find(&id).unwrap().phase {
            Phase::Disputed => "another_judge",
            Phase::Refuted => "not_paid",
            _ => "paid_later",
        };
        let mut gains = BTreeMap::new();
        for (who, was) in people {
            let gain = balance(doc, &who).saturating_sub(was);
            if gain > 0 {
                gains.insert(who, gain);
            }
        }
        json!({"added":added,"claim":claim,"by":by,"gets":gains})
    })?;
    Ok(reply)
}

fn main() {
    let root = env::current_dir().unwrap();
    assert!(root.starts_with(env::temp_dir().canonicalize().unwrap()));
    assert_eq!(env::args().nth(1).as_deref(), Some("3"));
    let path = root.join("market.deals");
    File::options()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&path)
        .unwrap();
    let mut store = Store::with_keys(path.to_str().unwrap(), path.clone()).with_sync();
    let mut agent = Agent::certified().unwrap();
    let mut output = io::stdout().lock();
    for line in io::stdin().lock().lines() {
        let line = line.unwrap();
        assert!(line.len() < 1 << 24);
        let (key, src, args, queries): Packet = serde_json::from_str(&line).unwrap();
        let emitted = if let Some([op, graph]) = src.as_array().map(Vec::as_slice)
            && op == 58
        {
            match agent.request(&json!([58, key, graph, [3, args]])) {
                Ok(frame) => frame,
                Err((e, i)) => {
                    serde_json::to_writer(&mut output, &(-1, e, i)).unwrap();
                    writeln!(output).unwrap();
                    output.flush().unwrap();
                    continue;
                }
            }
        } else {
            agent.request(&json!([46, key, src, args])).unwrap()
        };
        let bytes: Vec<u8> = serde_json::from_value(emitted[1].clone()).unwrap();
        let data = String::from_utf8(bytes).unwrap();
        assert!(data.ends_with('\n'));
        let (status, receipt) = match commit(&mut store, &data) {
            Ok(v) => (0, v),
            Err(e) => (1, lines::fault(&e)),
        };
        let (doc, revision) = store.read_versioned().unwrap();
        let rows: Vec<_> = queries.into_iter().map(|q| observe(doc, q)).collect();
        serde_json::to_writer(&mut output, &(status, receipt, revision, rows, emitted)).unwrap();
        writeln!(output).unwrap();
        output.flush().unwrap();
    }
}
