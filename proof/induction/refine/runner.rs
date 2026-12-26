use serde_json::{Value, from_value, json};
use std::{
    collections::BTreeSet,
    env, fs,
    io::{Read, Write},
    process::{Child, Command, Stdio},
};

struct Channel {
    child: Child,
    frames: usize,
    left: u64,
    serial: u64,
    pages: usize,
    calls: usize,
    charges: Vec<(u64, u64)>,
}

impl Channel {
    fn open() -> Self {
        let child = Command::new(env::var_os("ZYME").unwrap())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        Self {
            child,
            frames: 0,
            left: 65536,
            serial: 0,
            pages: 0,
            calls: 0,
            charges: Vec::new(),
        }
    }

    fn frame(&mut self, data: &[u8]) -> Vec<u8> {
        assert!(data.len() < 1 << 24);
        let send = self.child.stdin.as_mut().unwrap();
        send.write_all(&(data.len() as u32).to_le_bytes()).unwrap();
        send.write_all(data).unwrap();
        send.flush().unwrap();
        let recv = self.child.stdout.as_mut().unwrap();
        let mut size = [0; 4];
        recv.read_exact(&mut size).unwrap();
        let n = u32::from_le_bytes(size) as usize;
        assert!((1..1 << 24).contains(&n));
        let mut buf = vec![0; n];
        recv.read_exact(&mut buf).unwrap();
        self.frames += 1;
        buf
    }

    fn ask(&mut self, q: Value) -> Value {
        let request = rmp_serde::to_vec(&q).unwrap();
        rmp_serde::from_slice(&self.frame(&request)).unwrap()
    }

    fn tool(&mut self, mut q: Value) -> Value {
        let tokens = q["tokens"].as_u64().unwrap_or(384);
        q["tokens"] = json!(tokens);
        q["reserve"] = json!(512);
        if self.calls == 0 {
            q["remaining"] = json!(self.left);
        }
        self.calls += 1;
        let mut result = self.ask(json!([52, q]));
        assert_eq!(result[0], 52);
        let mut page = result[1].take();
        let left = number(&page["left"]);
        page["left"] = json!(self.left);
        let charge = serde_json::to_vec(&page.to_string()).unwrap().len() as u64 + 5;
        assert!(charge <= tokens && left >= 512);
        assert_eq!(left + charge, self.left);
        self.charges.push((tokens, charge));
        self.left = left;
        page.as_object_mut().unwrap().remove("left");
        if let Some(id) = page["ref"].as_u64() {
            if q["get"].is_number() {
                assert_eq!(id, q["get"]);
                self.pages += 1;
            } else {
                self.serial += 1;
                assert_eq!(id, self.serial);
            }
        }
        page
    }

    fn stored(&mut self, mut q: Value, rows: &[Value]) -> u64 {
        q["take"] = json!(0);
        let record = self.tool(q);
        let id = number(&record["ref"]);
        assert_eq!(record, json!({"ref":id,"n":rows.len()}));
        let mut position = 0;
        let mut cursor = json!({"get":id,"from":0});
        while position < rows.len() {
            cursor["take"] = json!(2);
            let mut page = self.tool(cursor);
            assert_eq!(page["n"], rows.len());
            let actual = list(&page["data"]);
            assert!((1..=2).contains(&actual.len()));
            let end = position + actual.len();
            assert_eq!(actual, &rows[position..end]);
            position = end;
            cursor = page["next"].take();
            if position == rows.len() {
                assert!(cursor.is_null());
            } else {
                assert_eq!(cursor, json!({"get":id,"from":position}));
            }
        }
        id
    }

    fn fault(&mut self, q: Value, error: &str, at: usize) {
        let result = self.tool(q);
        assert_eq!(result["fault"], error, "{result}");
        assert_eq!(result["at"], at);
        assert!(result.get("ref").is_none());
    }

    fn build(&mut self, q: Value, train: &Value) -> u64 {
        let r = self.tool(q);
        let id = number(&r["ref"]);
        assert_eq!(r["n"], 1);
        let card = &r["data"][0];
        assert_eq!(card["examples"], list(train).len());
        assert_eq!(card["arity"], list(&train[0][0]).len());
        assert_eq!(card["next"]["ref"], id);
        assert_eq!(card["next"]["call"], "run");
        id
    }

    fn report(
        &mut self,
        id: u64,
        xs: &Value,
        expected: Option<(usize, &Value)>,
        retain: bool,
    ) -> Value {
        let r = self.tool(json!({"call":"check","ref":id,"args":xs}));
        let report = number(&r["ref"]);
        let mut record = if let Some((i, got)) = expected {
            json!({"ok":false,"at":i,"got":got})
        } else {
            json!({"ok":true,"n":list(xs).len()})
        };
        if retain {
            record["next"] = json!({"call":"improve","ref":report});
        }
        assert_eq!(r, json!({"ref":report,"n":1,"data":[record]}));
        r
    }

    fn finish(mut self) -> Value {
        drop(self.child.stdin.take());
        let mut tail = Vec::new();
        self.child
            .stdout
            .take()
            .unwrap()
            .read_to_end(&mut tail)
            .unwrap();
        assert!(tail.is_empty() && self.child.wait().unwrap().success());
        json!({"frames":self.frames,"queries":self.calls,"pages":self.pages,"records":self.serial,"debit":65536-self.left})
    }
}

fn number(v: &Value) -> u64 {
    v.as_u64().unwrap()
}
fn list(v: &Value) -> &[Value] {
    v.as_array().unwrap()
}

fn answer(v: &Value) -> String {
    match v.as_bool() {
        Some(b) => format!(".bit {b}"),
        None => format!(".num {}", number(v)),
    }
}

fn observed(v: &Value) -> String {
    if v.is_null() {
        "none".into()
    } else {
        format!("(some ({}))", answer(v))
    }
}

fn tests(v: &Value) -> String {
    let items = list(v)
        .iter()
        .map(|row| {
            let args: Vec<u64> = from_value(row[0].clone()).unwrap();
            assert_eq!(list(row).len(), 2);
            format!("⟨{args:?},{}⟩", answer(&row[1]))
        })
        .collect::<Vec<_>>();
    format!("[{}]", items.join(","))
}

include!("runner/evidence.rs");
fn edges(agent: &mut Channel, proof: &mut Evidence, seed: &Value) {
    let id = agent.build(json!({"call":"learn","args":seed}), seed);
    let xs = json!([[[2], 5]]);
    let n = proof.packet(agent, id, seed, &xs);
    let r = agent.report(id, &xs, Some((0, &json!(4))), true);
    let feedback = &r["ref"];
    agent.fault(
        json!({"call":"improve","ref":feedback,"args":seed}),
        "reference",
        0,
    );
    agent.fault(r["data"][0]["next"].clone(), "search", 8192);
    assert_eq!(agent.tool(json!({"get":feedback})), r);
    agent.stored(json!({"call":"examples","ref":id}), list(seed));
    agent.report(id, seed, None, false);
    proof.fact("conflict_report",&format!("review s{n} x{n} = .miss 0 (some (.num 4)) (some (h{n} ++ [⟨[2],.num 5⟩])) := by decide +kernel"));
    proof.fact("impossible",&format!("¬∃ m, Trained m (h{n} ++ [⟨[2],.num 5⟩]) := conflicting (x := ⟨[2],.num 4⟩) (by decide +kernel) rfl (by decide +kernel)"));

    let invalid = [
        (json!([]), "arity", 25, 0),
        (json!([[[0], 0], [[1], false]]), "type", 3, 1),
        (json!([[[0], 0], [[1, 2], 3]]), "arity", 25, 2),
        (json!([[[1, 2], false]]), "type", 3, 0),
    ];
    for (i, (args, name, code, at)) in invalid.iter().enumerate() {
        agent.fault(json!({"call":"check","ref":id,"args":args}), name, *at);
        proof.fact(
            &format!("fault{i}"),
            &format!(
                "review s{n} {} = .fault {code} {at} := by decide +kernel",
                tests(args)
            ),
        );
    }
    let many = json!(vec![seed[0].clone(); 4096]);
    agent.report(id, &many, None, false);
    agent.fault(
        json!({"call":"check","ref":id,"args":vec![seed[0].clone();4097]}),
        "limit",
        4097,
    );
    proof.fact("max_rows",&format!("review s{n} (List.replicate 4096 ⟨[0],.num 0⟩) = .pass 4096 := by\n  apply check_pass.mpr\n  simp only [List.length_replicate,Agrees,List.mem_replicate]\n  refine ⟨by decide,by decide,?_,trivial⟩\n  rintro x ⟨_,rfl⟩\n  decide +kernel"));
    proof.fact("too_many",&format!("review s{n} (List.replicate 4097 ⟨[0],.num 0⟩) = .fault 4 4097 := by\n  unfold review check\n  rw [List.length_replicate,ite_eq_left (by decide)]"));
    let suffix = json!([[[3], 9], [[0], false]]);
    agent.report(id, &suffix, Some((0, &json!(6))), true);
    proof.fact("stop_before_type_fault",&format!("review s{n} {} = .miss 0 (some (.num 6)) (some (h{n} ++ [⟨[3],.num 9⟩])) := by decide +kernel",tests(&suffix)));

    let full = json!((0..16).map(|i| json!([[i], i * 2])).collect::<Vec<_>>());
    let p = agent.build(json!({"call":"learn","args":full}), &full);
    let x = json!([[[17], 52]]);
    let k = proof.packet(agent, p, &full, &x);
    let f = agent.report(p, &x, Some((0, &json!(34))), false);
    agent.fault(json!({"call":"improve","ref":f["ref"]}), "reference", 0);
    proof.fact(
        "full",
        &format!("review s{k} x{k} = .miss 0 (some (.num 34)) none := by decide +kernel"),
    );

    let compiled = agent.tool(json!({"call":"compile","args":[["arg",0],["add",0,0]]}));
    let plain = number(&compiled["ref"]);
    assert_eq!(compiled["data"][0]["examples"], 0);
    agent.stored(
        json!({"call":"graph","ref":plain}),
        &[
            json!([2, 10, 1, 0, 0, []]),
            json!([2, 32, 1, 0, 0, [0, 0]]),
            json!([3, 0, 1, 0, 0, [1]]),
        ],
    );
    let plain_check = agent.report(plain, &xs, Some((0, &json!(4))), false);
    agent.fault(
        json!({"call":"improve","ref":plain_check["ref"]}),
        "reference",
        0,
    );
    agent.fault(
        json!({"call":"improve","ref":plain,"args":seed}),
        "example",
        0,
    );
    proof.fact(
        "no_training",
        &format!("check s{n}.model [] x{n} = .miss 0 (some (.num 4)) none := by decide +kernel"),
    );
}

fn eviction(agent: &mut Channel, seed: &Value) {
    let id = agent.build(json!({"call":"learn","args":seed}), seed);
    let original = agent.tool(json!({"get":id}));
    for age in 0..8 {
        assert_eq!(agent.serial, id + age);
        let need = agent.tool(json!({"call":"learn","args":seed,"tokens":111}));
        assert_eq!(need, json!({"need":112}));
        agent.fault(json!({"get":id,"from":2}), "arity", 2);
        assert_eq!(agent.tool(json!({"get":id})), original);
        agent.report(id, seed, None, false);
    }
    agent.fault(json!({"get":id}), "reference", 0);
    agent.fault(json!({"call":"check","ref":id,"args":seed}), "reference", 0);
    assert_eq!(agent.serial, id + 8);
}

fn main() {
    let mut agent = Channel::open();
    let mut evidence = Evidence::open();
    let seed = json!([[[0], 0], [[2], 4]]);
    evidence.repairs(
        &mut agent,
        seed.clone(),
        json!([[[1], 2], [[3], 9]]),
        &[(1, json!(6)), (0, json!(1))],
    );
    evidence.fact(
        "counterexample",
        "Regression s0 s1 x0 := regression advance0 report0 report1",
    );
    evidence.repairs(
        &mut agent,
        json!([[[1, 1], 2], [[1, 2], 3]]),
        json!([[[u64::MAX, 1], 2]]),
        &[(0, Value::Null)],
    );
    evidence.repairs(
        &mut agent,
        json!([[[0], true], [[1], true]]),
        json!([[[2], false]]),
        &[(0, json!(true))],
    );
    edges(&mut agent, &mut evidence, &seed);
    eviction(&mut agent, &seed);
    evidence.fact(
        "cost",
        &format!(
            "Budget.used 512 65536 {:?} = {} := by decide +kernel",
            agent.charges,
            65536 - agent.left
        ),
    );
    let result = agent.finish();
    let rounds = std::mem::take(&mut evidence.rounds);
    let regression = std::mem::take(&mut evidence.regression);
    println!(
        "{}",
        json!({"v":1,"scope":"refine","kernel":evidence.finish(),"wire":result,"rounds":rounds,"regression":regression})
    );
}
