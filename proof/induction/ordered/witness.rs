use crate::oracle::Row;
use serde_json::Value;
use std::{fmt::Write, fs, path::Path};

fn term(v: &Value) -> String {
    let Some(r) = Row::decode(v) else {
        return "none".to_owned();
    };
    let offsets = r.offsets.map(|n| n.to_string()).join(",");
    let claim = r
        .claim
        .map_or_else(|| "none".to_owned(), |b| format!("some {b}"));
    format!(
        "some ⟨{},{},{},{},{},{},{},{offsets},{claim}⟩",
        r.phase, r.method, r.session, r.red, r.calls, r.bytes, r.lookup
    )
}

fn observed(reply: &Value) -> String {
    if reply[0] == -1 {
        return format!(".inl ({},{})", reply[1], reply[2]);
    }
    let b = &reply[1][5];
    format!(".inr ⟨{},{},{}⟩", b[0], b[1], b[2])
}

#[derive(Default)]
pub struct Kernel {
    source: String,
    names: Vec<String>,
    links: usize,
}

impl Kernel {
    pub fn record(&mut self, rev: &Value, body: &Value, reply: &Value) {
        let name = format!("result{}", self.names.len());
        let revision = rev.as_str().unwrap_or_default().as_bytes();
        let mut tactic = "";
        let rows = match body.as_array() {
            None => "none".to_owned(),
            Some(items) => {
                let n = if items.len() > 4094 {
                    let base = crate::cases::silent(0);
                    items.iter().take_while(|v| **v == base).count()
                } else {
                    0
                };
                let tail = items[n..].iter().map(term).collect::<Vec<_>>().join(",");
                if n == 0 {
                    format!("(some [{tail}])")
                } else {
                    tactic = "rw [compressed _ _ (silentClass .before)]; ";
                    format!("(some (List.replicate {n} (silent .before) ++ [{tail}]))")
                }
            }
        };
        writeln!(
            self.source,
            "theorem {name} : project {revision:?} {rows} = {} := by {tactic}decide +kernel",
            observed(reply)
        )
        .unwrap();
        self.names.push(format!("``{name}"));
    }

    pub fn links(&mut self, receipts: &Value, view: &Value) {
        fn fields(names: &Value) -> Vec<u8> {
            names
                .as_array()
                .unwrap()
                .iter()
                .map(|v| match v.as_str().unwrap() {
                    "bytes" => 0,
                    "node_offsets" => 1,
                    "v1" => 2,
                    _ => panic!(),
                })
                .collect()
        }
        let spec: Value = serde_json::from_slice(include_bytes!(
            "../../../src/agent/context/calls/claims.json"
        ))
        .unwrap();
        let binding = spec["bindings"]
            .as_array()
            .unwrap()
            .iter()
            .find(|x| x[0] == 192)
            .unwrap();
        let offered = fields(&binding[10]);
        for row in &view.as_array().unwrap()[3..5] {
            let consumer = spec["consumers"]
                .as_array()
                .unwrap()
                .iter()
                .find(|x| x[0] == row[1])
                .unwrap();
            assert_eq!(binding[5], consumer[7]);
            let required = fields(&consumer[8]);
            let present = receipts
                .as_array()
                .unwrap()
                .iter()
                .any(|r| r[0] == binding[0] && r[1] == consumer[0]);
            let gaps = fields(&row[3]);
            let status = match row[2].as_str().unwrap() {
                "blocked" => "blocked",
                "verify_equivalence" => "verify",
                "replayed" => "replayed",
                _ => panic!(),
            };
            let name = format!("policy{}", self.links);
            writeln!(self.source,"theorem {name} : link {offered:?} {required:?} {present} = (.{status},{gaps:?}) := by decide +kernel").unwrap();
            self.names.push(format!("``{name}"));
            self.links += 1;
        }
    }

    pub fn write(&self, path: &Path) {
        fs::write(
            path,
            format!(
                "import Capacity\nimport Links\nopen Ordered\n{}run_cmd Rewards.audit [{}]\n",
                self.source,
                self.names.join(",")
            ),
        )
        .unwrap();
    }
}
