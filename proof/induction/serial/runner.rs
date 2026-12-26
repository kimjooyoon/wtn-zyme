use serde_json::{Value, from_str, from_value, json};
use std::{env, fs};
mod wire;
use wire::{Wire, reference, restore};

const INITIAL: [&str; 11] = [
    "learn", "find", "load", "load", "load", "load", "load", "find", "check", "find", "load",
];
const BLOCKED: [&str; 4] = ["load", "improve", "find", "ledger"];

struct Item {
    id: u32,
    kind: &'static str,
    page: Value,
    model: Option<(Vec<u8>, Vec<u8>)>,
}

struct Trial<'a> {
    fixture: &'a Value,
    image: &'a [u8],
    wire: Wire,
    base: u32,
    rows: Vec<Item>,
    steps: Vec<Value>,
    checks: usize,
    batches: usize,
    input: Vec<u8>,
    ledger: Value,
}

fn words(batch: &Value, f: impl Fn(u64) -> u64) -> Vec<u8> {
    batch
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|x| f(x.as_u64().unwrap()).to_le_bytes())
        .collect()
}

fn origin(fixture: &Value) -> Vec<u8> {
    let mut wire = Wire::open(None);
    let start = wire.page(json!({"call":"learn","args":fixture["seed"]}));
    assert_eq!(start["ref"], 1);
    let image = wire.program(1, None).unwrap();
    assert_eq!(wire.finish().len(), 2);
    image
}

impl<'a> Trial<'a> {
    fn new(fixture: &'a Value, image: &'a [u8], base: u32, seeded: bool) -> Self {
        let mut wire = Wire::open(seeded.then_some(base));
        if !seeded {
            wire.warm(base, image);
        }
        let ledger = wire.call(json!([38, fixture["events"]]));
        assert_eq!(ledger[0], 38);
        Self {
            fixture,
            image,
            wire,
            base,
            rows: vec![],
            steps: vec![],
            checks: 0,
            batches: 0,
            input: words(&fixture["batch"], |x| x),
            ledger,
        }
    }

    fn malformed(&mut self) {
        let wire = &mut self.wire;
        let key = self.base + 11;
        let mut long = vec![0x92, 53, 0xcf];
        long.extend(u64::from(key).to_be_bytes());
        let mut extra = reference(key);
        extra.push(0);
        for bytes in [long, extra, vec![0x92, 53, 0xce, 255, 255, 255]] {
            assert_eq!(wire.frame(&bytes), [0x93, 255, 13, 2]);
        }
        let mut short = reference(key);
        short[0] = 0x93;
        short.extend([0xc4, 2, 0]);
        assert_eq!(wire.frame(&short), [0x93, 255, 13, short.len() as u8]);
        assert_eq!(wire.frame(&restore(&[])), [0x93, 255, 27, 0]);
        assert_eq!(wire.call(json!([56, [], true])), json!([-1, 27, 2]));
        assert_eq!(
            wire.page(json!({"tokens":111,"call":"events"})),
            json!({"need":112})
        );
        for id in [0, u64::from(u32::MAX) + 1, u64::MAX] {
            assert_eq!(
                wire.page(json!({"get":id})),
                json!({"fault":"reference","at":0})
            );
        }
        assert_eq!(wire.program(0, None), None);
    }

    fn sample(&mut self) -> Value {
        let mut live = vec![];
        let mut programs = vec![];
        for (i, row) in self.rows.iter().enumerate() {
            let lookup = row.kind == "lookup";
            let newer = self.rows[i + 1..]
                .iter()
                .filter(|r| (r.kind == "lookup") == lookup)
                .count();
            let page = self.wire.page(json!({"get":row.id,"take":64}));
            let artifact = self.wire.program(row.id, None);
            let predictions = self.wire.program(row.id, Some(&self.input));
            self.checks += 1;
            if newer >= if lookup { 2 } else { 8 } {
                assert_eq!(page, json!({"fault":"reference","at":0}));
                assert_eq!((artifact, predictions), (None, None));
            } else {
                assert_eq!(page, row.page);
                live.push(page["ref"].as_u64().unwrap());
                if let Some((image, expected)) = &row.model {
                    assert_eq!(artifact.as_ref(), Some(image));
                    assert_eq!(predictions.as_ref(), Some(expected));
                    programs.push(row.id);
                    self.batches += 1;
                } else {
                    assert_eq!((artifact, predictions), (None, None));
                }
            }
        }
        assert_eq!(live.len(), 10);
        json!([live, programs])
    }

    fn page(&mut self, op: &str) -> (&'static str, Value) {
        let (kind, q) = match op {
            "learn" => (
                "learned",
                json!({"call":"learn","args":self.fixture["seed"]}),
            ),
            "find" => (
                "lookup",
                json!([8, ["run", "available"], ["improve", "available"]]),
            ),
            "check" => (
                "feedback",
                json!({"call":"check","ref":self.base+1,"args":self.fixture["checks"]}),
            ),
            "improve" => ("learned", json!({"call":"improve","ref":self.base+9})),
            "ledger" => {
                let mut args = vec![json!(5)];
                args.extend_from_slice(self.fixture["events"].as_array().unwrap());
                ("data", json!({"call":"ledger","args":args}))
            }
            "image" => ("image", json!({"call":"image","ref":self.base+1})),
            _ => unreachable!(),
        };
        let page = self.wire.page(q);
        let result = if page["fault"] == "limit" {
            assert_eq!(page["at"], 0);
            assert!(page.get("ref").is_none() && page.get("data").is_none());
            Value::Null
        } else {
            assert!(page.get("fault").is_none(), "{page}");
            let key = page["ref"].as_u64().unwrap();
            let data = &page["data"];
            match op {
                "find" => assert_eq!(*data, json!([[1, 2]])),
                "check" => assert_eq!(
                    *data,
                    json!([{"ok":false,"at":1,"got":6,"next":{"call":"improve","ref":key}}])
                ),
                "ledger" => {
                    let projected: Vec<_> = self.ledger[1]
                        .as_array()
                        .unwrap()
                        .iter()
                        .map(|r| json!([r[0], r[2]]))
                        .collect();
                    assert_eq!(*data, Value::Array(projected));
                }
                "learn" | "improve" => {
                    assert_eq!(data[0]["examples"], if op == "learn" { 2 } else { 3 })
                }
                "image" => {
                    let hex: String = self.image.iter().map(|b| format!("{b:02x}")).collect();
                    assert_eq!(
                        data.as_array()
                            .unwrap()
                            .iter()
                            .map(|v| v.as_str().unwrap())
                            .collect::<String>(),
                        hex
                    );
                }
                _ => unreachable!(),
            }
            json!(key)
        };
        (kind, result)
    }

    fn attempt(&mut self, op: &str) {
        let expected = (self.base + self.rows.len() as u32).checked_add(1);
        let (kind, answer) = if op == "load" {
            let reply = self.wire.frame(&restore(self.image));
            assert_eq!(
                reply,
                expected.map_or_else(|| vec![0x93, 255, 4, 0], reference)
            );
            ("plain", json!(self.wire.capture()))
        } else {
            let (kind, key) = self.page(op);
            assert_eq!(key, json!(expected));
            (kind, key)
        };
        if let Some(id) = expected {
            let page = self.wire.page(json!({"get":id,"take":64}));
            assert_eq!(page["ref"], id);
            assert_eq!(page["n"], page["data"].as_array().unwrap().len());
            assert!(page.get("next").is_none());
            let model = if matches!(kind, "plain" | "learned") {
                assert_eq!(page["data"][0]["next"]["ref"], id);
                let artifact = self.wire.program(id, None).unwrap();
                if op != "improve" {
                    assert_eq!(artifact, self.image);
                }
                let batch = words(&self.fixture["batch"], |x| {
                    if op == "improve" { x * x } else { x * 2 }
                });
                Some((artifact, batch))
            } else {
                None
            };
            self.rows.push(Item {
                id,
                kind,
                page,
                model,
            });
        }
        let seen = if self.rows.len() >= INITIAL.len() {
            self.sample()
        } else {
            Value::Null
        };
        self.steps.push(json!([kind, answer, seen]));
    }

    fn run(mut self, final_op: &str) -> (Value, Vec<Vec<u8>>) {
        for op in INITIAL {
            self.attempt(op);
        }
        self.malformed();
        self.attempt(final_op);
        if self.base == u32::MAX - 12 {
            self.malformed();
            for op in BLOCKED {
                self.attempt(op);
            }
        }
        assert_eq!(
            self.wire.call(json!([38, self.fixture["events"]])),
            self.ledger
        );
        let replies = self.wire.finish();
        let report = json!({"seed":self.base,"final":final_op,"frames":replies.len(),"checks":self.checks,
          "batches":self.batches,"steps":self.steps});
        (report, replies)
    }
}

fn main() {
    let fixture = from_str(include_str!("../handles/scope.json")).unwrap();
    let image = origin(&fixture);
    let extended = env::args().nth(1).unwrap() == "1";
    let policy: Value = from_str(include_str!("scope.json")).unwrap();
    let cases: Vec<(u32, String)> = from_value(policy["cases"].clone()).unwrap();
    let mut trials = vec![];
    let mut frames = 2;
    let mut controls = 0;
    let mut matched = 0;
    let mut warm = 0;
    for (n, op) in cases {
        let (trial, seeded) = Trial::new(&fixture, &image, n, true).run(&op);
        frames += seeded.len();
        if n <= 244 || (extended && n == 65524) {
            let (same, stock) = Trial::new(&fixture, &image, n, false).run(&op);
            assert_eq!(same, trial);
            assert_eq!(stock.len(), seeded.len());
            for (i, (a, b)) in stock.iter().zip(&seeded).enumerate() {
                assert_eq!(a, b, "{n} {i}");
            }
            frames += stock.len() + n as usize;
            controls += 1;
            matched += stock.len();
            warm += n;
        }
        trials.push(trial);
    }
    let count = |k: &str| trials.iter().map(|t| t[k].as_u64().unwrap()).sum::<u64>();
    let total = trials
        .iter()
        .map(|t| t["steps"].as_array().unwrap().len())
        .sum::<usize>();
    let mut report = json!({"trials":trials.len(),"controls":controls,"matched":matched,
        "frames":frames,"warm":warm,"checks":count("checks"),"batches":count("batches"),"steps":total});
    let selected = env::args().nth(2).unwrap_or_default();
    if !selected.is_empty() {
        let n: usize = selected.parse().unwrap();
        let step = trials
            .iter()
            .flat_map(|t| t["steps"].as_array().unwrap())
            .nth(n);
        let Some(step) = step else {
            std::process::exit(2)
        };
        report["selected"] = json!([n, step]);
    }
    if let Some(path) = env::var_os("SERIAL_CAPTURE") {
        fs::write(path, serde_json::to_vec(&trials).unwrap()).unwrap();
    }
    println!("{report}");
}
