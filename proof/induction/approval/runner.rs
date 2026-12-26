mod harness;
#[path = "../ordered/wire.rs"]
mod wire;

use serde_json::{Value, from_slice, json, to_vec};
use sha2::{Digest, Sha256};
use std::{env, fmt::Write as _, fs};
use wire::{Wire, sha};

const OPEN: &[u8] = include_bytes!("opening.bin");
const SPAN: &[u8] = include_bytes!("../ecosystem/equivalence/order/received.span.json");
const SEQUENCE: &[u8] = include_bytes!("../ecosystem/equivalence/order/received.sequence.json");
const SAMPLE: &[u8] = include_bytes!("../ecosystem/equivalence/order/received.sequence.cases.json");

fn opening() -> &'static [u8] {
    OPEN
}
fn tag(fault: Option<&(u32, usize)>) -> [usize; 2] {
    fault.map_or([0, 0], |&(code, pos)| [code as usize, pos])
}

fn frame(xs: &[u8], steps: u64, action: u64) -> Vec<u8> {
    let mut payload = Sha256::digest(SEQUENCE).to_vec();
    payload.extend(&xs[44..110]);
    payload.extend([
        u8::try_from(steps - 1).unwrap(),
        u8::try_from(action).unwrap(),
    ]);
    payload.extend(&xs[110..]);
    let mut result = vec![0; 4];
    result.extend([147, 3, 25, 198]);
    result.extend_from_slice(&u32::try_from(payload.len()).unwrap().to_be_bytes());
    result.extend_from_slice(&payload);
    let length = u32::try_from(result.len() - 4).unwrap();
    result[..4].copy_from_slice(&length.to_le_bytes());
    result
}

mod history;
include!("selector.rs");

impl Trace {
    fn initialize(&mut self, wtn: &Value) {
        self.body.insert_str(0, "import Link\n");
        self.body.push_str("open Approval Octets\n");
        let body = &mut self.body;
        writeln!(
            body,
            "def revision : Bytes := {:?}",
            wtn.as_str().unwrap().as_bytes()
        )
        .unwrap();
        writeln!(body, "def original : Bytes := {OPEN:?}").unwrap();
        writeln!(
            body,
            "def oldPin : Bytes := {:?}",
            Sha256::digest(SPAN).to_vec()
        )
        .unwrap();
        writeln!(
            body,
            "def newPin : Bytes := {:?}",
            Sha256::digest(SEQUENCE).to_vec()
        )
        .unwrap();
        writeln!(body, "def ledger : Bytes := {:?}", &OPEN[76..108]).unwrap();
        body.push_str("def policy (f : Bytes → Bytes) : Approval.Policy := ⟨oldPin,newPin,f⟩\n");
        self.check("origin", "Shape oldPin ledger 17 original");
        self.check(
            "width",
            "original.length = 174 ∧ newPin.length = 32 ∧ oldPin.length = 32",
        );
    }
    fn check(&mut self, name: &str, claim: &str) {
        self.names.push(name.to_owned());
        writeln!(self.body, "theorem {name} : {claim} := by decide +kernel").unwrap();
    }
    fn captured(&mut self, id: usize, action: u64, wire: &[u8], chosen: u64, record: &Value) {
        let n = number(&record["size"][4]);
        let w = wire.len();
        for (k, key) in ["request", "wirePin", "replyPin"].iter().enumerate() {
            let bytes = hex::decode(record["pair"][k].as_str().unwrap()).unwrap();
            assert_eq!(bytes.len(), 32);
            writeln!(self.body, "def {key}{id} : Bytes := {bytes:?}").unwrap();
        }
        writeln!(self.body, "def wire{id} : Bytes := {wire:?}").unwrap();
        writeln!(
            self.body,
            "def consent{id} : Consent := ⟨revision,2,16,{action},request{id}⟩"
        )
        .unwrap();
        writeln!(self.body,"def record{id} : Record := ⟨consent{id},ledger,17,{w},wirePin{id},{n},replyPin{id},{chosen}⟩").unwrap();
        writeln!(self.body, "def bound{id} : Bound := ⟨record{id},wire{id}⟩").unwrap();
        self.check(
            &format!("lower{id}"),
            &format!("promote newPin 16 {action} original = wire{id}"),
        );
        self.check(
            &format!("back{id}"),
            &format!("restore oldPin wire{id} = original"),
        );
    }
    fn conclude(mut self, routes: &[Vec<String>]) {
        self.body.push_str("def records := [record0, record1]\ndef failing : Host Nat := fun s _ => (s+1,.fault 21 17)\n");
        for (id, outs) in routes.iter().enumerate() {
            let proof = include_str!("fixture.in")
                .replace("ROUTES", &outs.join(","))
                .replace('@', &id.to_string());
            self.names.extend(
                proof
                    .lines()
                    .filter_map(|line| line.strip_prefix("theorem "))
                    .map(|line| line.split_once(' ').unwrap().0.to_owned()),
            );
            self.body.push_str(&proof);
        }
        self.write();
    }
}

fn packet(z: &mut Host) -> Trace {
    let job = z.ask(json!([62, 7]));
    assert_eq!(job[0], 19);
    let built = z.ask(job.clone());
    assert_eq!(built, json!([19, built[1], 8, [], 0, []]));
    let src = &built[1];
    let reply = z.ask(json!([12, src]));
    assert_eq!(reply[0], 12);
    let plan = &reply[1];
    assert_eq!(z.ask(json!([4, src])), json!([4, plan[5]]));
    assert_eq!(z.ask(json!([0, src])), json!([0, 1, [], 8]));
    let program: Value = from_slice(include_bytes!("program.json")).unwrap();
    assert_eq!(
        program,
        json!([
            sig(&job[1]),
            list(&job[1][3]).len(),
            list(src).len(),
            list(&plan[2]).len(),
            list(&plan[3]).len(),
            sig(&json!([job, built, plan]))
        ])
    );
    Trace::packet(&job[1], &built, plan)
}

type Host = Wire<{ 1 << 20 }>;

fn faults(z: &mut Host, request: &Value, full: bool) -> Value {
    let mut mutations = Vec::new();
    for (path, value, err) in [
        ("/3/0", json!(""), [27, 2]),
        (
            "/3/0",
            json!("0000000000000000000000000000000000000000"),
            [36, 0],
        ),
        ("/3/1", json!(1), [36, 0]),
        ("/3/2", json!(1), [27, 2]),
        ("/3/2", json!(256), [36, 0]),
        ("/3/2", json!(257), [27, 2]),
        ("/3/3", json!(2), [27, 2]),
        ("/3/4", json!("A".repeat(64)), [27, 0]),
        ("/3/4", json!("0".repeat(64)), [36, 0]),
        ("/4", json!("00"), [4, 0]),
        ("/4", json!("0"), [27, 3]),
        ("/4", json!("00".repeat(65535)), [4, 3]),
    ] {
        let mut test = request.clone();
        *test.pointer_mut(path).unwrap() = value;
        mutations.push((test, err));
    }
    let mut by_position = [0, 0];
    for i in 0..OPEN.len() {
        if !full && ![0, 4, 8, 12, 43, 44, 75, 76, 107, 108, 109, 110, 173].contains(&i) {
            continue;
        }
        let mut xs = OPEN.to_vec();
        xs[i] ^= 1;
        let at = usize::from((44..76).contains(&i) || i >= 110);
        by_position[at] += 1;
        let mut altered = request.clone();
        altered[4] = json!(hex::encode(xs));
        mutations.push((altered, [31, at]));
    }
    for (frame, [code, index]) in &mutations {
        assert_eq!(z.ask(frame.clone()), json!([-1, code, index]));
    }
    json!([mutations.len(), by_position])
}

fn main() {
    let full = env::args().nth(1).unwrap() == "1";
    let pick = env::args().nth(2).and_then(|s| s.parse::<usize>().ok());
    let data: Value = from_slice(include_bytes!("receipt.json")).unwrap();
    let cases: Value = from_slice(SAMPLE).unwrap();
    let choices: Value = from_slice(include_bytes!("choices.json")).unwrap();
    let reference = &data["batch"][4][0];
    let wtn = &reference[2][2];
    assert_eq!(reference[0], 25);
    assert_eq!(sha(SEQUENCE), reference[4]["policy"]);
    assert_eq!(&OPEN[12..44], Sha256::digest(SPAN).as_slice());
    assert_eq!(OPEN.len(), 174);
    let mut z = Host::open();
    let mut trace = full.then(|| packet(&mut z));
    if let Some(t) = &mut trace {
        t.initialize(wtn);
    }
    let clock: Value = from_slice(include_bytes!("clock.json")).unwrap();
    let prior: Value = from_slice(include_bytes!("prior.json")).unwrap();
    assert_eq!(prior[2][2], *wtn);
    let mut routes = vec![Vec::new(), Vec::new()];
    let mut actual = Vec::new();
    let mut failures = Vec::new();
    let mut selected = [0, 0];
    let mut protected = Vec::new();
    for index in 0..2 {
        let record = &reference[4]["metrics"][index];
        let label = &cases["bench"][index];
        let action = label[2].as_u64().unwrap();
        assert_eq!(*label, json!([17, 16, 1 - index]));
        let wire = frame(OPEN, 16, action);
        assert_eq!(sha(&wire), record["pair"][1]);
        assert_eq!(wire.len(), record["size"][3]);
        assert_eq!(hex::encode(&OPEN[76..108]), record["pair"][3]);
        let row = &choices[index];
        assert_eq!(row[1], 25);
        assert_eq!(row[2], index);
        let chosen = row[7].as_u64().unwrap();
        let costs = [
            number(&record["ns"][0]),
            number(&record["ns"][1]),
            number(&record["rss"][0]),
            number(&record["rss"][1]),
            number(&record["size"][0]),
            number(&record["size"][1]),
            number(&record["size"][2]),
            number(&record["size"][3]),
        ];
        assert_eq!(json!(costs), row[3]);
        let check = history::History::new(record, &clock, true);
        assert_eq!(json!(check.counts), row[5]);
        assert_eq!(check.resolved, row[6]);
        assert!(!check.detail.is_empty());
        assert_eq!(history::work(&prior[4]["metrics"][index], record), 7);
        let keep = if check.resolved { 15 } else { 13 };
        let [raw, goal] = if full {
            run(&mut z, &[costs])[0]
        } else {
            expected(&costs)
        };
        assert_eq!(json!([raw, goal]), row[4]);
        assert_eq!(raw & keep & !check.fragile, chosen);
        assert_eq!(goal & keep, row[8]);
        if let Some(t) = &mut trace {
            t.sample(
                index,
                &costs,
                &check.support,
                [raw, goal],
                chosen,
                goal & keep,
            );
        }
        let consent = json!([wtn, 2, 16, action, record["pair"][0]]);
        let mut captured = None;
        for bit in 0..4 {
            let metric = 520 + bit;
            let active = chosen & (1 << bit) != 0;
            let detail = z.ask(json!([62, 6, metric, 25, index]));
            let target = if active { 25 } else { 0 };
            assert_eq!(detail[1][0][4], target);
            assert_eq!(detail[1][1][1], row[9]);
            assert_eq!(detail[1][1][3], data["source"]);
            assert_eq!(detail[1][1][2], record["size"][4]);
            let request = json!([62, 8, metric, consent, hex::encode(OPEN)]);
            let mut compiled = vec![
                json!([target, 25, index, metric, 16, action]),
                json!(["scope", row[9], data["source"]]),
            ];
            if active {
                compiled.push(json!(["expect", record["size"][4], record["pair"][2]]));
                compiled.push(json!(["frame", [3, 2, 3], hex::encode(&wire)]));
            } else {
                compiled.push(json!(["retain", [62, 6, metric, 25, index]]));
            }
            let response = z.ask(request.clone());
            assert_eq!(response, json!([62, compiled]));
            routes[index].push(
                if response[1][0][0] == 25 {
                    ".ok (some bound@)"
                } else {
                    ".ok none"
                }
                .to_owned(),
            );
            let mut swapped = request.clone();
            swapped[3][3] = json!(1 - action);
            assert_eq!(z.ask(swapped), json!([-1, 36, 0]));
            if active {
                captured = Some(hex::decode(response[1][3][2].as_str().unwrap()).unwrap());
            }
            selected[usize::from(active)] += 1;
            protected.push(json!([request, response]));
            if bit == 1 || bit == 2 {
                failures.push(faults(&mut z, &request, full));
                assert_eq!(z.ask(request), response);
            }
        }
        let captured = captured.unwrap();
        if let Some(t) = &mut trace {
            t.captured(index, action, &captured, chosen, record);
        }
        actual.push(json!([
            index,
            action,
            chosen,
            row[9],
            record["pair"][0],
            sha(&captured),
            record["pair"][2],
            record["size"][4]
        ]));
    }
    let paired = z.calls;
    drop(z);
    if let Some(t) = trace {
        t.conclude(&routes);
    }
    let evidence = pick.map(|id| actual[id].clone());
    let report = json!({"paired":paired,"selected":selected,"cases":actual,"source":data["source"],"wtn":wtn,
        "opening":sha(OPEN),"digest":sha(&to_vec(&protected).unwrap()),"faults":failures,
        "synthetic":harness::synthetic(full),"evidence":evidence});
    println!("{report}");
}
