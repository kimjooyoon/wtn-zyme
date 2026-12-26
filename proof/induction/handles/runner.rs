use serde_json::{Value, from_value, json};
use std::{env, fs};
#[cfg(kernel)]
mod live;
use wtn_zyme::Agent;

#[repr(u8)]
#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Skip,
    Data,
    Lookup,
    Plain,
    Learned,
    Feedback,
    Image,
}
use Kind::*;

struct Saved {
    kind: Kind,
    rows: Value,
    program: Option<(Vec<u8>, Vec<u8>)>,
}

struct Step {
    kind: Kind,
    serial: usize,
    live: Vec<usize>,
    programs: Vec<usize>,
    guard: Option<[bool; 2]>,
}

impl Step {
    fn row(&self) -> Value {
        json!([self.kind as u8, self.serial, self.live, self.guard])
    }
}

fn words(xs: impl Iterator<Item = u64>) -> Vec<u8> {
    xs.flat_map(u64::to_le_bytes).collect()
}

fn predictions(batch: &[u64], stage: u8) -> Vec<u8> {
    words(batch.iter().map(|&x| match stage {
        0 => x * 2,
        1 => x * x,
        2 => x * x.max(2),
        _ => unreachable!(),
    }))
}

fn id(reply: &Value) -> usize {
    reply["ref"]
        .as_u64()
        .or_else(|| reply["next"]["get"].as_u64())
        .unwrap() as usize
}

struct Session {
    agent: Agent,
    log: Vec<Saved>,
    steps: Vec<Step>,
    batch: Vec<u64>,
    input: Vec<u8>,
    probes: usize,
    stale: usize,
    batches: usize,
    wire: usize,
    budget: u64,
}

impl Session {
    fn new(cfg: &Value) -> Self {
        let spec: Value =
            serde_json::from_str(&fs::read_to_string("context.json").unwrap()).unwrap();
        let contract = &cfg["contract"];
        for (key, lane) in [("records", "records"), ("find", "lookups")] {
            assert_eq!(spec[key]["cache"], format!("fifo:{}", contract[lane]));
        }
        assert_eq!(spec["find"]["wire"][0], 56);
        assert_eq!(spec["budget"]["execution_floor"], contract["floor"]);
        assert_eq!(contract["records"], 8);
        assert_eq!(contract["lookups"], 2);
        let batch: Vec<u64> = from_value(cfg["batch"].clone()).unwrap();
        Self {
            agent: Agent::open(None).unwrap(),
            log: vec![],
            steps: vec![],
            input: words(batch.iter().copied()),
            batch,
            probes: 0,
            stale: 0,
            batches: 0,
            wire: 0,
            budget: 4096,
        }
    }

    fn send(&mut self, frame: Value, limit: u64) -> Value {
        let mut reply = self.agent.request(&frame).unwrap();
        assert_eq!(reply[0], frame[0]);
        self.wire += 1;
        let mut page = reply[1].take();
        if page.is_null() {
            assert!(limit < 112);
            return page;
        }
        let left = page["left"].as_u64().unwrap();
        page["left"] = json!(self.budget);
        let cost = serde_json::to_vec(&page.to_string()).unwrap().len() as u64 + 5;
        assert_eq!(left + cost, self.budget);
        assert!(cost <= limit.min(4096) && left >= 17);
        self.budget = left;
        page.as_object_mut().unwrap().remove("left");
        page
    }

    fn call(&mut self, mut q: Value) -> Value {
        let limit = q["tokens"].as_u64().unwrap_or(4096);
        self.budget = 65536;
        q["tokens"] = json!(limit);
        q["remaining"] = json!(self.budget);
        q["reserve"] = json!(17);
        self.send(json!([52, q]), limit)
    }

    fn get(&mut self, key: usize) -> Value {
        self.call(json!({"get":key,"take":64}))
    }

    fn resident(&self, key: usize) -> bool {
        let lookup = self.log[key - 1].kind == Lookup;
        let newer = self.log[key..]
            .iter()
            .filter(|x| (x.kind == Lookup) == lookup)
            .count();
        newer < if lookup { 2 } else { 8 }
    }

    fn probe(&mut self, kind: Kind, guard: Option<[bool; 2]>) {
        let mut live = vec![];
        let mut programs = vec![];
        for key in 1..=self.log.len() + 1 {
            let page = self.get(key);
            let image = self.agent.program_image(key as u32);
            let batch = self.agent.program_batch(key as u32, &self.input);
            self.probes += 1;
            if key > self.log.len() || !self.resident(key) {
                assert_eq!(page["fault"], "reference", "{key} {page}");
                assert_eq!(page["at"], 0);
                assert_eq!(image, Err((36, 0)));
                assert_eq!(batch, Err((36, 0)));
                self.stale += usize::from(key <= self.log.len());
                continue;
            }
            live.push(id(&page));
            if batch.is_ok() {
                programs.push(key)
            }
            let row = &self.log[key - 1];
            assert_eq!(page["ref"], key);
            assert_eq!(page["data"], row.rows);
            assert_eq!(page["n"], row.rows.as_array().unwrap().len());
            assert!(page["next"].is_null());
            if let Some((bytes, expected)) = &row.program {
                assert_eq!(image.as_ref().unwrap(), bytes);
                assert_eq!(batch.as_ref().unwrap(), expected);
                self.batches += 1;
            } else {
                assert_eq!(image, Err((36, 0)));
                assert_eq!(batch, Err((36, 0)));
            }
        }
        if let Some([run, improve]) = guard {
            let any = |k| live.iter().any(|&key| self.log[key - 1].kind == k);
            assert_eq!(run, any(Plain) || any(Learned));
            assert_eq!(improve, any(Learned) || any(Feedback));
        }
        self.steps.push(Step {
            kind,
            serial: self.log.len(),
            live,
            programs,
            guard,
        });
    }

    fn keep(
        &mut self,
        kind: Kind,
        page: Value,
        stage: Option<u8>,
        guard: Option<[bool; 2]>,
    ) -> usize {
        let key = id(&page);
        assert_eq!(key, self.log.len() + 1);
        assert!(page["fault"].is_null());
        let snapshot = self.get(key);
        let rows = &snapshot["data"];
        let data = rows.as_array().unwrap();
        assert_eq!(snapshot["n"], data.len());
        if let Some(first) = page["data"].as_array() {
            assert_eq!(first, &data[..first.len()]);
        }
        let program = stage.map(|i| {
            (
                self.agent.program_image(key as u32).unwrap(),
                predictions(&self.batch, i),
            )
        });
        assert_eq!(program.is_some(), matches!(kind, Plain | Learned));
        self.log.push(Saved {
            kind,
            rows: rows.clone(),
            program,
        });
        self.probe(kind, guard);
        key
    }

    fn add(&mut self, kind: Kind, q: Value, stage: Option<u8>) -> usize {
        let page = self.call(q);
        self.keep(kind, page, stage, None)
    }

    fn guard(&mut self, run: bool, improve: bool) -> usize {
        let available = if run { "available" } else { "needs_program" };
        let trainable = if improve {
            "available"
        } else {
            "needs_examples"
        };
        let reply = self.send(
            json!([56, [8, ["run", available], ["improve", trainable]], 4096]),
            4096,
        );
        assert_eq!(reply["data"], json!([[1, 2]]));
        self.keep(Lookup, reply, None, Some([run, improve]))
    }

    fn fault(&mut self, q: Value, fault: &str, at: usize) {
        let page = self.call(q);
        assert_eq!(page["fault"], fault, "{page}");
        assert_eq!(page["at"], at);
        assert!(page.get("ref").is_none());
        self.probe(Skip, None);
    }

    fn pauses(&mut self) {
        let page = self.call(json!({"q":"?","tokens":111}));
        assert_eq!(page, json!({"need":112}));
        self.probe(Skip, None);
        assert!(self.send(json!([56, [], 0]), 0).is_null());
        self.probe(Skip, None);
        assert_eq!(self.agent.request(&json!([56, [], true])), Err((27, 2)));
        self.probe(Skip, None);
    }
}

impl Session {
    fn mixed(&mut self, cfg: &Value) {
        let seed = &cfg["seed"];
        let checks = &cfg["checks"];
        self.guard(false, false);
        let p0 = self.add(Learned, json!({"call":"learn","args":seed}), Some(0));
        let f0 = self.add(
            Feedback,
            json!({"call":"check","ref":p0,"args":checks}),
            None,
        );
        assert_eq!(
            self.log[f0 - 1].rows,
            json!([{"ok":false,"at":1,"got":6,"next":{"call":"improve","ref":f0}}])
        );
        let q0 = self.guard(true, true);
        self.fault(json!({"call":"run","ref":q0,"args":[[1]]}), "reference", 0);
        self.fault(json!({"call":"run","ref":f0,"args":[[1]]}), "reference", 0);
        self.pauses();
        let page = self.send(json!([56, [4, "event"], 112]), 112);
        assert!(page["next"].is_object());
        let cursor = page["next"].clone();
        let q1 = self.keep(Lookup, page, None, None);
        assert_eq!(self.log[q1 - 1].rows.as_array().unwrap().len(), 8);
        let mut next = cursor;
        next["tokens"] = json!(4096);
        let start = next["from"].as_u64().unwrap() as usize;
        let tail = self.call(next);
        assert_eq!(tail["ref"], q1);
        assert_eq!(
            tail["data"].as_array().unwrap(),
            &self.log[q1 - 1].rows.as_array().unwrap()[start..]
        );
        self.probe(Skip, None);
        for i in 0..7 {
            self.add(Data, json!({"call":"events","take":0}), None);
            self.add(
                Lookup,
                if i % 2 == 0 {
                    json!({"q":"??comments"})
                } else {
                    json!({"q":"find"})
                },
                None,
            );
            self.guard(i < 6, true);
        }
        self.fault(json!({"call":"run","ref":p0,"args":[[1]]}), "reference", 0);
        assert!(self.resident(f0));
        let p1 = self.add(Learned, json!({"call":"improve","ref":f0}), Some(1));
        self.fault(json!({"call":"improve","ref":f0}), "reference", 0);
        let f1 = self.add(
            Feedback,
            json!({"call":"check","ref":p1,"args":checks}),
            None,
        );
        assert_eq!(
            self.log[f1 - 1].rows,
            json!([{"ok":false,"at":0,"got":1,"next":{"call":"improve","ref":f1}}])
        );
        let e1 = self.add(Data, json!({"call":"examples","ref":p1}), None);
        assert_eq!(self.log[e1 - 1].rows, json!([seed[0], seed[1], checks[1]]));
        for _ in 0..4 {
            self.add(Lookup, json!({"q":"?run"}), None);
            self.add(Lookup, json!({"call":"find","args":["improve"]}), None);
            self.guard(true, true);
        }
        let p2 = self.add(Learned, json!({"call":"improve","ref":f1}), Some(2));
        let e2 = self.add(Data, json!({"call":"examples","ref":p2}), None);
        assert_eq!(
            self.log[e2 - 1].rows,
            json!([seed[0], seed[1], checks[1], checks[0]])
        );
        let passed = self.add(Data, json!({"call":"check","ref":p2,"args":checks}), None);
        assert_eq!(self.log[passed - 1].rows, json!([{"ok":true,"n":2}]));
        let events = &cfg["events"];
        let full = self.agent.request(&json!([38, events])).unwrap();
        assert_eq!(full[0], 38);
        let selected = full[1]
            .as_array()
            .unwrap()
            .iter()
            .map(|r| json!([r[0], r[2]]))
            .collect::<Vec<_>>();
        let mut args = vec![json!(5)];
        args.extend_from_slice(events.as_array().unwrap());
        let ledger = self.add(Data, json!({"call":"ledger","args":args}), None);
        assert_eq!(self.log[ledger - 1].rows, Value::Array(selected));
        self.guard(true, true);
        self.fault(
            json!({"call":"run","ref":p2,"args":{"get":ledger,"col":2}}),
            "arity",
            0,
        );
        let result = self.add(
            Data,
            json!({"call":"run","ref":p2,"args":{"get":ledger,"col":1}}),
            None,
        );
        assert_eq!(self.log[result - 1].rows, json!([[9], [9], [0], [9]]));
        let image = self.add(Image, json!({"call":"image","ref":p2}), None);
        let bytes = self.agent.program_image(p2 as u32).unwrap();
        self.guard(true, true);
        let restored = self.add(
            Plain,
            json!({"call":"restore","args":{"get":image}}),
            Some(2),
        );
        assert_eq!(self.agent.program_image(restored as u32).unwrap(), bytes);
        let loaded = self.agent.load_program(&bytes).unwrap();
        let page = self.get(loaded as usize);
        self.keep(Plain, page, Some(2), None);
        assert_eq!(self.agent.program_image(loaded).unwrap(), bytes);
        self.guard(true, true);
        self.add(Data, json!({"call":"events"}), None);
        self.guard(true, false);
        self.fault(json!({"call":"run","ref":p2,"args":[[3]]}), "reference", 0);
        self.fault(json!({"call":"improve","ref":loaded}), "example", 0);
        for _ in 0..5 {
            self.add(Data, json!({"call":"events"}), None);
        }
        let descr = self.add(Data, json!({"q":"graph"}), None);
        assert_eq!(self.log[descr - 1].rows[0]["example"]["ref"], loaded);
        self.guard(true, false);
        let dropped = self.add(Data, json!({"q":"graph"}), None);
        assert_eq!(self.log[dropped - 1].rows[0]["requires"], "program");
        self.guard(false, false);
    }

    fn report(&self) -> Value {
        let count = |kind| self.log.iter().filter(|r| r.kind == kind).count();
        json!({"steps":self.steps.len(),"records":self.log.len()-count(Lookup),"lookups":count(Lookup),
           "skips":self.steps.len()-self.log.len(),"guards":self.steps.iter().filter(|s|s.guard.is_some()).count(),
           "probes":self.probes,"expired":self.stale,"batches":self.batches,"frames":self.wire})
    }
}

fn main() {
    let cfg: Value = serde_json::from_str(include_str!("scope.json")).unwrap();
    let mut s = Session::new(&cfg);
    s.mixed(&cfg);
    let mut report = json!({"v":1,"scope":"handles","rust":s.report()});
    assert_eq!(report["rust"], cfg["rust"]);
    #[cfg(kernel)]
    {
        report["kernel"] = live::verify(&s.steps);
        assert_eq!(report["kernel"], cfg["kernel"]["expected"]);
    }
    assert_eq!(cfg["contract"]["selector"], json!([0, s.steps.len() - 1]));
    if let Some(selection) = env::args().nth(1).filter(|v| !v.is_empty()) {
        let n = selection
            .parse::<usize>()
            .ok()
            .filter(|&i| i < s.steps.len())
            .unwrap_or_else(|| std::process::exit(2));
        let before = n
            .checked_sub(1)
            .map(|i| s.steps[i].row())
            .unwrap_or(json!([0, 0, [], null]));
        report["evidence"] = json!({"step":n,"before":before,"after":s.steps[n].row(),"programs":s.steps[n].programs});
    }
    println!("{report}");
}
