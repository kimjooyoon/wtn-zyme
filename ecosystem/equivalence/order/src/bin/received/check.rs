use super::*;
use serde::Deserialize;

#[path = "reorder.rs"]
pub(crate) mod reorder;
#[path = "split.rs"]
mod split;

const FORMAT: &[u8] = include_bytes!("../../../received.inspect.json");
const DATA: &[u8] = include_bytes!("../../../received.direct.json");
type Input<'a> = (u8, &'a str);

#[derive(Deserialize)]
struct Cases {
    v: u8,
    source: String,
    ops: Vec<(String, String)>,
    phases: [String; 9],
    ids: [String; 4],
    actor: [usize; 4],
    mix: [u64; 6],
    bond_deposit: u64,
    utf8: Vec<u8>,
    encoded: String,
    bench: [String; 2],
    clock: [String; 3],
    expected: Value,
}

#[derive(Deserialize)]
struct Format {
    v: u8,
    ops: [String; 3],
}

fn call(i: usize) -> u64 {
    if i.is_multiple_of(2) {
        (1 << 53) - 1 - i as u64
    } else {
        i as u64
    }
}

fn frame(seed: &Seed, list: &[Input<'_>]) -> Vec<u8> {
    let mut data = [hash(FORMAT), hash(&seed[0]), hash(&seed[1])].concat();
    data.extend((list.len() as u16).to_le_bytes());
    for (i, (op, key)) in list.iter().enumerate() {
        data.extend(call(i).to_le_bytes());
        data.push(*op);
        data.extend((key.len() as u16).to_le_bytes());
        data.extend(key.as_bytes());
    }
    let mut wire = wrap(&data);
    wire[6] = 14;
    wire
}

impl Format {
    fn op(&self, name: &str) -> u8 {
        self.ops.iter().position(|s| s == name).unwrap() as u8
    }

    fn request(&self, list: &[Input<'_>], mixed: bool) -> Vec<u8> {
        rpc(list
            .iter()
            .enumerate()
            .filter(|(_, (op, _))| mixed || *op != 0)
            .map(|(i, (op, key))| (call(i), self.ops[*op as usize].as_str(), json!({"id":key}))))
    }
}

#[derive(Default)]
struct Coverage {
    bytes: usize,
    rows: usize,
    reference: usize,
    classes: [usize; 5],
    checks: Vec<Value>,
}

struct Run<'a> {
    lab: &'a Lab,
    cases: Cases,
    spec: Format,
    receipt: &'a str,
}

impl Run<'_> {
    fn compare(
        &self,
        seen: &mut Coverage,
        tag: usize,
        seed: &Seed,
        actor: usize,
        id: &str,
        delivered: Option<&str>,
    ) {
        let question = self.lab.host["questions"][0][0].as_str().unwrap();
        let list: Vec<_> = self
            .cases
            .ops
            .iter()
            .map(|(op, target)| {
                let key = match target.as_str() {
                    "question" => question,
                    "order" => id,
                    "receipt" => self.receipt,
                    "missing" => "absent",
                    _ => panic!(),
                };
                (self.spec.op(op), key)
            })
            .collect();
        let bin = frame(seed, &list);
        let dir = Root::new(seed);
        let answer = dir.query(&self.lab.program, &["3", &actor.to_string()], &bin);
        assert_eq!(&dir.read(), seed);
        assert_eq!(fs::read_dir(&dir.0).unwrap().count(), 2);
        let rows = lines(&answer);
        assert_eq!(rows.len(), list.len());
        let mut selected = Vec::new();
        let mut receipt = Vec::new();
        let mut status = Vec::new();
        for (i, (line, &(op, key))) in answer
            .split_inclusive(|&b| b == b'\n')
            .zip(&list)
            .enumerate()
        {
            let row = &rows[i];
            assert_eq!(row["jsonrpc"], "2.0");
            assert_eq!(row["id"], call(i));
            assert!(row.get("error").is_none());
            let reply = &row["result"];
            if op == 0 {
                receipt.push((call(i), key.to_owned()));
                status.extend_from_slice(line);
            } else {
                selected.extend_from_slice(line);
                seen.reference += 1;
            }
            seen.classes[if reply["isError"] == true {
                if reply.get("structuredContent").is_some() {
                    4
                } else {
                    3
                }
            } else {
                op as usize
            }] += 1;
        }
        let args = [".", "mcp", "--as", self.lab.actor(actor)];
        let origin = Root::new(seed);
        let baseline = origin.query(&self.lab.wtn, &args, &self.spec.request(&list, false));
        assert_eq!(&origin.read(), seed);
        assert_eq!(body(&baseline), selected, "{tag} {actor}");
        let v13 = Root::new(seed);
        let legacy = v13.query(
            &self.lab.program,
            &["3", &actor.to_string()],
            &encode(seed, &receipt),
        );
        assert_eq!(&v13.read(), seed);
        assert_eq!(legacy, status);
        if let Some((peer, _)) = &self.lab.linked {
            let public = Root::new(seed);
            let mcp = public.query(peer, &args, &self.spec.request(&list, true));
            assert_eq!(&public.read(), seed);
            assert_eq!(body(&mcp), answer, "{tag} {actor}");
        }
        let order = &rows[0]["result"];
        let receipt = &rows[1]["result"];
        let text = &rows[2]["result"];
        assert_eq!(text, &rows[7]["result"]);
        if actor == 2 {
            assert_eq!(receipt["structuredContent"]["status"], "received");
            assert_eq!(receipt["structuredContent"]["receipt"], self.receipt);
        } else {
            assert_eq!(receipt["isError"], true);
        }
        if tag == 0 {
            assert_eq!(order["isError"], true);
        } else {
            assert_eq!(order["structuredContent"]["phase"], self.cases.phases[tag]);
        }
        if tag == 4 {
            let [_, gross, fee, net, free, earned] = self.cases.mix;
            assert_eq!(
                order["structuredContent"]["paid"],
                json!({"gross":gross,"fee":fee,"net":net,"free":free,"earned":earned,"day":0})
            );
        }
        match delivered {
            Some(value) if matches!(actor, 2 | 3) => {
                assert_eq!(text["structuredContent"]["value"], value);
                assert_eq!(
                    text["structuredContent"].get("encoding").is_some(),
                    tag == 7
                );
            }
            Some(value) => {
                let facts = &text["structuredContent"];
                assert_eq!(text["isError"], true);
                assert!(facts.get("value").is_none());
                assert_eq!(facts["refusal"], "not_paid");
                assert_eq!(facts["bytes"], value.len());
                assert_eq!(facts["sha256"], deals::hash(value.as_bytes()));
            }
            None => {
                assert_eq!(text["isError"], true);
                assert!(text.get("structuredContent").is_none());
            }
        }
        seen.rows += rows.len();
        seen.bytes += answer.len();
        seen.checks
            .push(json!([tag, actor, deals::hash(&bin), deals::hash(&answer)]));
    }

    fn measure(&self, seed: &Seed, id: &str) -> Value {
        let list = self
            .cases
            .bench
            .each_ref()
            .map(|name| (self.spec.op(name), id));
        let wire = frame(seed, &list);
        let mcp = self.spec.request(&list, false);
        let wtn = Root::new(seed);
        let zyme = Root::new(seed);
        let expected = wtn.query(
            &self.lab.wtn,
            &[".", "mcp", "--as", self.lab.actor(2)],
            &mcp,
        );
        let out = zyme.query(&self.lab.program, &["3", "2"], &wire);
        assert_eq!(body(&expected), out);
        assert_eq!(&wtn.read(), seed);
        assert_eq!(&zyme.read(), seed);
        self.lab
            .measure_pair(&self.lab.wtn, seed, list.len(), &mcp, &wire, &out)
    }
}

fn faults(run: &Run<'_>, paid: &Seed, first: &Seed, dotted: &Seed, long: &Seed) -> usize {
    let mut n = 0;
    let mut reject = |seed: &Seed, actor: &str, wire: &[u8], code: u8, at: usize| {
        let dir = Root::new(seed);
        let (output, _) = dir.run(&run.lab.program, &["3", actor], wire, false);
        assert_eq!(output.status.code(), Some(1));
        assert!(output.stdout.is_empty());
        assert_eq!(output.stderr, format!("[-1,{code},{at}]\n").as_bytes());
        assert_eq!(&dir.read(), seed);
        n += 1;
    };
    let key = run.lab.host["order"][0].as_str().unwrap();
    let question = run.lab.host["questions"][0][0].as_str().unwrap();
    let mixed = [(0, question), (1, key), (2, key)];
    let good = frame(first, &mixed);
    reject(paid, "2", &good, 31, 1);
    reject(first, "2", &frame(paid, &mixed), 31, 1);
    let mut other = first.clone();
    other[0].extend_from_slice(b"retract ocr1 by mina\n");
    reject(&other, "2", &good, 31, 0);
    let mut wrong = good.clone();
    wrong[6] = 13;
    reject(first, "2", &wrong, 31, 2);
    reject(first, "0", &good, 18, 0);
    for op in [3, 13, 14, 255] {
        reject(first, "2", &frame(first, &[(2, key), (op, key)]), 26, 1);
    }
    let part = &run.cases.ids[3];
    let wire = frame(dotted, &[(2, part), (1, part)]);
    for role in ["1", "4"] {
        reject(dotted, role, &wire, 26, 1);
    }
    let reads = vec![(1, key); 128];
    let origin = Root::new(long);
    let raw = origin.query(
        &run.lab.wtn,
        &[".", "mcp", "--as", run.lab.actor(2)],
        &run.spec.request(&reads, false),
    );
    assert_eq!(&origin.read(), long);
    let mut length = 0;
    let ceiling = serde_json::from_slice::<Value>(SPEC).unwrap()["limits"]["output"]
        .as_u64()
        .unwrap() as usize;
    let stop = body(&raw)
        .split_inclusive(|&b| b == b'\n')
        .position(|row| {
            length += row.len();
            length > ceiling
        })
        .unwrap();
    let shorter = Root::new(long);
    let ok = shorter.query(&run.lab.program, &["3", "2"], &frame(long, &reads[..stop]));
    assert_eq!(ok, body(&raw)[..ok.len()]);
    assert_eq!(lines(&ok).len(), stop);
    assert_eq!(&shorter.read(), long);
    reject(long, "2", &frame(long, &reads[..=stop]), 4, stop);
    n
}

pub(super) fn check(lab: &Lab, paid: &Seed, offered: &Seed, first: &Seed, receipt: &str) -> Value {
    let cases: Cases = serde_json::from_slice(DATA).unwrap();
    let spec: Format = serde_json::from_slice(FORMAT).unwrap();
    assert_eq!(cases.v, spec.v);
    assert_eq!(spec.v, 14);
    let run = Run {
        lab,
        cases,
        spec,
        receipt,
    };
    let cases = &run.cases;
    let order = &lab.host["order"];
    let id = order[0].as_str().unwrap();
    let buyer = lab.actor(2);
    let maker = lab.actor(3);
    let cancel = Root::new(offered);
    cancel.add(&lab.wtn, &format!("cancel {id} {buyer}"));
    let [exact, pending, encoded, part] = &cases.ids;
    let [grant, total, ..] = cases.mix;
    let content = std::str::from_utf8(&cases.utf8).unwrap();
    let hash_order = Root::new(paid);
    hash_order.add(&lab.wtn, &format!("grant {buyer} {grant}"));
    hash_order.add(
        &lab.wtn,
        &format!(
            "offer {exact} {buyer} {total} sha256-{}",
            deals::hash(&cases.utf8)
        ),
    );
    hash_order.add(
        &lab.wtn,
        &format!("prove {exact} {maker} {}", lines::to_hex(&cases.utf8)),
    );
    let open = |key: &str, text: &str| {
        let dir = Root::new(paid);
        dir.add(&lab.wtn, &format!("deposit {maker} {}", cases.bond_deposit));
        dir.add(&lab.wtn, &format!("offer {key} {buyer} {}", order[3]));
        dir.add(
            &lab.wtn,
            &format!("claim {key} {maker} {}", lines::to_hex(text.as_bytes())),
        );
        dir
    };
    let draft = open(pending, content);
    let waiting = draft.read();
    draft.add(&lab.wtn, &format!("accept {pending} {buyer}"));
    let part_order = open(part, content);
    part_order.add(&lab.wtn, &format!("accept {part} {buyer}"));
    let dotted = part_order.read();
    let mut seen = Coverage::default();
    for (tag, (seed, key, body)) in [
        (paid, id, None),
        (offered, id, None),
        (&cancel.read(), id, None),
        (first, id, Some(order[6].as_str().unwrap())),
        (&hash_order.read(), exact, Some(content)),
        (&waiting, pending, Some(content)),
        (&draft.read(), pending, Some(content)),
        (
            &open(encoded, &cases.encoded).read(),
            encoded,
            Some(cases.encoded.as_str()),
        ),
        (&dotted, part, Some(content)),
    ]
    .into_iter()
    .enumerate()
    {
        for actor in cases.actor {
            if !key.contains('.') || matches!(actor, 2 | 3) {
                run.compare(&mut seen, tag, seed, actor, key, body);
            }
        }
    }
    let long = open(id, &"a".repeat(2200)).read();
    let failures = faults(&run, paid, first, &dotted, &long);
    assert!(seen.classes.iter().all(|&count| count > 0));
    let records = json!({
        "groups":seen.checks.len(),"bytes":seen.bytes,"rows":seen.rows,
        "reference":seen.reference,"classes":seen.classes,"faults":failures,
        "sha256":deals::hash(&serde_json::to_vec(&seen.checks).unwrap())
    });
    assert_eq!(records, cases.expected);
    let split = split::check(&run);
    let repurchase = if split.is_null() {
        Value::Null
    } else {
        reorder::check(&run, first, &hash_order.read())
    };
    json!({"repurchase":repurchase,"split":split,"checks":records,"sha256":deals::hash(FORMAT),"paired":lab.linked.is_some(),
            "clock":cases.clock,"measure":run.measure(first,id)})
}
