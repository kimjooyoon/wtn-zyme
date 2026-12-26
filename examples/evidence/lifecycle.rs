use super::{Channel, file, host::*, judge::sha, score::num};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    fmt::Write,
    path::PathBuf,
};

fn arr(v: &Value) -> &[Value] {
    v.as_array().unwrap()
}
fn n(v: &Value) -> usize {
    usize::try_from(num(v)).unwrap()
}
fn word(v: &Value) -> &str {
    v.as_str().unwrap()
}
fn pin(v: &Value) -> String {
    sha(&serde_json::to_vec(v).unwrap())
}
fn load(name: &str) -> Value {
    file(&format!("ecosystem/equivalence/{name}.json"))
}
struct Schema {
    table: Value,
    meta: Value,
}
type Form = (usize, Vec<usize>);
impl Schema {
    fn new(c: &mut Channel) -> Self {
        let meta = load("protocol");
        let entries: Vec<_> = arr(&meta["ops"])
            .iter()
            .enumerate()
            .map(|(i, v)| {
                let forms: Vec<_> = arr(&v[2])
                    .iter()
                    .map(|f| word(f).bytes().map(|b| b - b'0').collect::<Vec<_>>())
                    .collect();
                json!([i, word(&v[0]).as_bytes(), v[1], forms])
            })
            .collect();
        let table = Value::Array(entries);
        assert_eq!(c.call(&json!([44])), json!([44, table]));
        Self { table, meta }
    }
    fn form(&self, r: &Value) -> Form {
        let op = n(&r[0]);
        let args = &arr(r)[1..];
        let mut valid = arr(&self.table[op][3]).iter().filter(|v| {
            let types = arr(v);
            args.len() == types.len()
                && args.iter().zip(types).all(|(arg, ty)| match arg {
                    Value::Number(_) => *ty == 0,
                    Value::String(_) => *ty == 1 || *ty == 2,
                    _ => arg[0] == *ty,
                })
        });
        let sig = arr(valid.next().unwrap()).iter().map(n).collect();
        assert!(valid.next().is_none());
        (op, sig)
    }
    fn lower(&self, c: &mut Channel, events: &[Value]) -> (Value, Value, Vec<u8>) {
        let mut nodes = vec![];
        let mut params = vec![];
        let mut types = vec![];
        let mut roots = vec![];
        let mut expected = String::new();
        let mut offsets = vec![];
        for event in events {
            let (op, signature) = self.form(event);
            let start = expected.len();
            expected.push_str(word(&self.meta["ops"][op][0]));
            let mut refs = vec![];
            for (arg, ty) in arr(event)[1..].iter().zip(signature) {
                let mut param = |kind, value| {
                    let i = nodes.len();
                    nodes.push(json!([1, kind]));
                    params.push(value);
                    types.push(kind);
                    i
                };
                expected.push(' ');
                let idx = match ty {
                    0 if arg.is_number() => {
                        write!(expected, "{}", num(arg)).unwrap();
                        param(0, arg.clone())
                    }
                    0 => {
                        let (a, b) = (param(0, arg[1].clone()), param(0, arg[2].clone()));
                        nodes.push(json!([4, self.meta["kernel"], [a, b]]));
                        write!(expected, "{}", num(&arg[1]) + num(&arg[2])).unwrap();
                        nodes.len() - 1
                    }
                    1 | 2 => {
                        expected.push_str(word(arg));
                        param(ty, json!(word(arg).as_bytes()))
                    }
                    3..=5 => {
                        let bytes = hex::decode(word(&arg[1])).unwrap();
                        let i = param(3, json!(bytes));
                        if ty == 3 {
                            expected.push_str(&hex::encode(bytes));
                            i
                        } else {
                            expected.push_str(if ty == 4 { "sha256-" } else { "check-" });
                            expected.push_str(&sha(&bytes));
                            nodes.push(json!([ty - 2, i]));
                            nodes.len() - 1
                        }
                    }
                    _ => unreachable!(),
                };
                refs.push(idx);
            }
            expected.push('\n');
            offsets.push([nodes.len(), start, expected.len() - start]);
            roots.push(nodes.len());
            nodes.push(json!([5, op, refs]));
        }
        let program = json!([1, nodes]);
        let key = pin(&json!([1, self.table, program]));
        let compiled = c.call(&json!([45, program]));
        assert_eq!(compiled[1], key);
        assert_eq!(compiled[2][0], json!(types));
        assert_eq!(compiled[2][2], json!(roots));
        let graph = arr(&compiled[2][1]);
        assert_eq!(graph.len(), nodes.len());
        let mut previous = None;
        for (i, (node, edge)) in nodes.iter().zip(graph).enumerate() {
            match num(&node[0]) {
                1 => assert_eq!(edge, &json!([node[1], [], null])),
                2 | 3 => assert_eq!(edge, &json!([num(&node[0]) + 2, [node[1]], null])),
                4 => assert!(
                    edge[0] == 0 && edge[1] == node[2] && edge[2][0] == 1 && edge[2][1] == 0
                ),
                5 => {
                    let signer = &self.table[n(&node[1])][2];
                    assert_eq!(edge, &json!([6, node[2], [node[1], signer, previous]]));
                    previous = Some(i);
                }
                _ => unreachable!(),
            }
        }
        let emitted = c.call(&json!([46, key, program, params]));
        assert_eq!(emitted, json!([46, expected.as_bytes(), offsets]));
        let v2 = json!([2, nodes]);
        let strict = c.call(&json!([45, v2]));
        assert_eq!(strict[1], pin(&json!([1, self.table, v2])));
        assert_eq!(strict[2], compiled[2]);
        let current = c.call(&json!([46, strict[1], v2, params]));
        if expected.is_ascii() {
            assert_eq!(current, emitted);
        } else {
            assert!(current[0] == -1 && current[1] == 27);
        }
        (
            json!([key, program, params]),
            emitted,
            expected.into_bytes(),
        )
    }
    fn queries(&self, actors: &Value, ids: &Value, extra: &Value) -> (Value, Vec<u8>) {
        let mut ordered = arr(ids).to_vec();
        ordered.push(json!("missing"));
        let mut items = vec![json!([0]), json!([3]), json!([9])];
        for op in [10, 11] {
            let mut q = vec![json!(op)];
            q.extend_from_slice(&ordered);
            q.extend(arr(ids).iter().rev().cloned());
            items.push(Value::Array(q));
        }
        for (op, people) in [(1, arr(actors)), (4, arr(actors)), (2, ordered.as_slice())] {
            items.extend(people.iter().map(|s| json!([op, s])));
        }
        items.extend_from_slice(arr(extra));
        let mut wire = vec![];
        let mut body = String::new();
        for query in items {
            let op = n(&query[0]);
            body.push_str(word(&self.meta["queries"][op]));
            let mut fields = vec![];
            for f in &arr(&query)[1..] {
                body.push(' ');
                body.push_str(word(f));
                fields.push(word(f).as_bytes());
            }
            body.push('\n');
            wire.push(json!([op, fields]));
        }
        (Value::Array(wire), body.into_bytes())
    }
}

struct Trial {
    input: Value,
    request: Vec<u8>,
    bytes: Vec<u8>,
    prior: Value,
    trace: Vec<u8>,
    totals: [usize; 3],
    w: PathBuf,
    z: PathBuf,
    process: Channel,
    _stage: Stage,
}
impl Trial {
    fn new(s: &Schema, a: &Value, ids: &Value, other: &Value) -> Self {
        let (input, request) = s.queries(a, ids, other);
        let stage = Stage::new();
        let w = stage.dir("wtn");
        let z = stage.dir("replay");
        let process = Channel::new(local(&z, "zyme-replay").arg("3"));
        Self {
            input,
            request,
            w,
            z,
            process,
            _stage: stage,
            bytes: vec![],
            prior: Value::Null,
            trace: vec![],
            totals: [0, 0, 0],
        }
    }
    fn step(&mut self, c: &mut Channel, s: &Schema, events: &[Value], ok: bool) -> Value {
        let (program, emit, body) = s.lower(c, events);
        self.compare(program, emit, body, ok, events.len())
    }
    fn compare(
        &mut self,
        mut program: Value,
        emit: Value,
        body: Vec<u8>,
        ok: bool,
        count: usize,
    ) -> Value {
        let response = pipe(&mut wtn(&self.w, "add"), &body);
        let status = u8::from(!ok);
        assert_eq!(response.status.code(), Some(status.into()));
        assert!(response.stderr.is_empty());
        let receipt = decode(&response.stdout);
        let answers = lines(&snapshot(&self.w, &self.request));
        assert_eq!(answers.len(), arr(&self.input).len());
        program.as_array_mut().unwrap().push(self.input.clone());
        let replay = self.process.call(&program);
        let [code, actual, rev, rows, lowered] = arr(&replay) else {
            panic!("replay")
        };
        assert_eq!(*code, status);
        assert_eq!(actual, &receipt);
        assert_eq!(*lowered, emit);
        assert_eq!(arr(rows), answers);
        let audit = &rows[0];
        assert_eq!(audit["adds_up"], true);
        assert_eq!(
            audit["issued"],
            audit["places"]
                .as_object()
                .unwrap()
                .values()
                .map(num)
                .sum::<u64>()
        );
        if ok {
            assert_eq!(receipt["added"], count);
            self.bytes.extend(body);
            self.totals[2] += count;
        } else {
            assert!(receipt["error"].is_string());
            assert_eq!(rows, &self.prior);
        }
        self.totals[usize::from(status)] += 1;
        assert_eq!(*rev, sha(&self.bytes));
        check_bytes(&history(&self.w), &self.bytes);
        check_bytes(&history(&self.z), &self.bytes);
        self.trace
            .extend(line(&json!([status, receipt, rev, rows])));
        self.prior = rows.clone();
        receipt
    }
}
fn replay(c: &mut Channel, s: &Schema) -> Value {
    let mut t = Trial::new(s, &json!(["alpha", "beta"]), &json!([]), &json!([]));
    let mut verified = vec![];
    let mut faults = 0;
    for (op, count, body, accepted) in [
        (1, 64, "deposit alpha 2\n", true),
        (3, 65, "withdraw alpha 2\n", false),
        (2, 32, "pay alpha beta 2\n", true),
        (3, 32, "withdraw alpha 2\n", true),
    ] {
        let mut nodes = vec![json!([1, 1]), json!([1, 0])];
        let mut args = vec![json!(b"alpha"), json!(2)];
        let refs = if op == 2 {
            nodes.push(json!([1, 1]));
            args.push(json!(b"beta"));
            vec![0, 2, 1]
        } else {
            vec![0, 1]
        };
        let base = nodes.len();
        nodes.extend((0..count).map(|_| json!([5, op, refs])));
        let src = json!([2, nodes]);
        let compiled = c.call(&json!([45, src]));
        let flat = c.call(&json!([46, compiled[1], src, args]));
        let payload = body.as_bytes().repeat(count);
        let spans = (0..count)
            .map(|i| [i + base, i * body.len(), body.len()])
            .collect::<Vec<_>>();
        assert_eq!(flat, json!([46, payload, spans]));
        let selected = c.call(&json!([61, src, args]));
        assert_eq!(selected[0], 61);
        let wire = &selected[1];
        assert_eq!(wire[0], 58);
        assert_eq!(wire[3], json!([3, compiled[1]]));
        assert_eq!(selected[3], compiled[1]);
        assert_eq!(selected[4], pin(&flat));
        assert_eq!(c.call(wire), flat);
        let packet = json!([wire[1], [58, wire[2]], compiled[1]]);
        if !verified.is_empty() {
            for i in [0, 2] {
                let mut bad = packet.clone();
                bad[i] = json!("0".repeat(64));
                bad.as_array_mut().unwrap().push(t.input.clone());
                assert_eq!(t.process.call(&bad), json!([-1, 31, 0]));
                check_bytes(&history(&t.z), &t.bytes);
                faults += 1;
            }
        }
        let receipt = t.compare(packet, flat, payload, accepted, count);
        if !accepted {
            assert_eq!(receipt["statement"], count)
        }
        verified.push(json!([
            selected[3],
            selected[4],
            count,
            accepted,
            pin(&receipt),
            sha(&t.bytes)
        ]))
    }
    t.process.finish();
    json!({"v":1,"checked":verified,"rejected_pins":faults,"queries":verified.len()*arr(&t.input).len()})
}
pub(super) fn cases(c: &mut Channel) -> Value {
    let s = Schema::new(c);
    let peers = file("ci/peers.json");
    let mut versions = json!({});
    for row in arr(&peers) {
        if matches!(word(&row[0]), "wtn" | "deals" | "lines") {
            versions[word(&row[0])] = row[2].clone();
        }
    }
    assert_eq!(versions.as_object().unwrap().len(), 3);
    let mut tests = vec![];
    let mut forms = [BTreeSet::new(), BTreeSet::new()];
    let mut totals = [0; 5];
    for case in arr(&load("cases")) {
        let mut t = Trial::new(&s, &case[1], &case[2], &case[3]);
        let steps = arr(&case[4]);
        for step in steps {
            let ok = step[0] == 1;
            let events = &arr(step)[1..];
            let r = t.step(c, &s, events, ok);
            let attempted = if !ok && events.len() > 1 {
                std::slice::from_ref(&events[n(&r["statement"]) - 1])
            } else {
                events
            };
            for event in attempted {
                forms[usize::from(ok)].insert(s.form(event));
            }
        }
        t.process.finish();
        let [ok, failed, count] = t.totals;
        let q = steps.len() * arr(&t.input).len();
        for (total, x) in totals.iter_mut().zip([ok, failed, count, q, t.bytes.len()]) {
            *total += x;
        }
        tests.push(json!([
            case[0],
            ok,
            failed,
            count,
            q,
            t.bytes.len(),
            sha(&t.bytes),
            sha(&t.trace)
        ]));
    }
    let mut expected = BTreeSet::new();
    for row in arr(&s.table) {
        for sig in arr(&row[3]) {
            expected.insert((n(&row[0]), arr(sig).iter().map(n).collect()));
        }
    }
    assert_eq!(forms[1], expected);
    assert_eq!(json!(tests), load("receipts"));
    json!({"replay":replay(c,&s),"peers":versions,"schema":pin(&s.table),"events":arr(&s.table).len(),"forms":forms.each_ref().map(BTreeSet::len),"cases":tests,"totals":totals})
}
fn counts(values: &[Value]) -> BTreeMap<&str, usize> {
    let mut totals = BTreeMap::new();
    for value in values {
        *totals
            .entry(value.as_str().unwrap_or("missing"))
            .or_default() += 1;
    }
    totals
}
fn states(cfg: &Value, rows: &Value, day: &Value, ids: &Value) {
    let current: Vec<_> = arr(ids)
        .iter()
        .map(|id| cfg["states"][n(id)].clone())
        .collect();
    let mut expected = current.clone();
    expected.push(Value::Null);
    expected.extend(current.iter().rev().cloned());
    assert_eq!(rows[2], json!({"day":day,"counts":counts(&current)}));
    assert_eq!(rows[3], json!({"day":day,"counts":counts(&expected)}));
    let phases = &rows[4];
    assert_eq!(&phases["day"], day);
    assert_eq!(
        word(&phases["codes"])
            .chars()
            .map(|code| phases["legend"].get(code.to_string()).unwrap().clone())
            .collect::<Vec<_>>(),
        expected
    );
    let claims: Vec<_> = arr(rows)
        .iter()
        .filter(|r| r.get("claim").is_some())
        .collect();
    assert_eq!(claims.len(), current.len());
    for (i, r) in claims.iter().enumerate() {
        assert_eq!(r["claim"], cfg["ids"][i]);
        assert_eq!(r["phase"], current[i]);
        assert_eq!(&r["today"], day);
    }
}
pub(super) fn boundary(c: &mut Channel) -> Value {
    let cfg = load("boundaries");
    let s = Schema::new(c);
    let steps = arr(&cfg["history"]);
    let mut covered = BTreeSet::new();
    let mut singles = vec![];
    let end = &arr(steps.last().unwrap())[..3];
    let mut group = end.to_vec();
    for r in steps {
        covered.extend(arr(&r[2]).iter().map(n));
        if r[1] == 0 {
            for e in &arr(r)[3..] {
                singles.push(json!([0, 0, [], e]));
                group.push(e.clone());
            }
        }
    }
    assert_eq!(covered, (0..arr(&cfg["states"]).len()).collect());
    singles.last_mut().unwrap().as_array_mut().unwrap()[..3].clone_from_slice(end);
    let batch = [Value::Array(group)];
    let mut runs = vec![];
    for stream in [steps, &singles, &batch] {
        let mut t = Trial::new(&s, &cfg["actors"], &cfg["ids"], &cfg["queries"]);
        for step in stream {
            let receipt = t.step(c, &s, &arr(step)[3..], step[1] == 0);
            if step[1] != 0 {
                assert_eq!(receipt["statement"], step[1]);
            }
            if !arr(&step[2]).is_empty() {
                states(&cfg, &t.prior, &step[0], &step[2]);
            }
        }
        t.process.finish();
        let a = sha(&t.bytes);
        let b = pin(&t.prior);
        assert_eq!(json!([a, b]), cfg["expected"]);
        runs.push(json!([
            stream.len(),
            stream.len() * arr(&t.input).len(),
            t.totals[2],
            t.totals[1],
            a,
            b
        ]));
    }
    json!({"phases":covered.len(),"runs":runs})
}
