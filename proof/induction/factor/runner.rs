mod oracle;
#[path = "../ordered/wire.rs"]
mod wire;

use oracle::{Cut, LABELS, brute, check, reassemble, rust, tokens};
use serde_json::{Value, from_slice, json, to_vec};
use std::{env, fmt::Write as _, fs};
use wire::{Wire, sha};

const HEAD: [u8; 5] = [4, 5, 6, 5, 7];

fn signature(v: &Value) -> String {
    sha(&to_vec(v).unwrap())
}

fn source(version: u8, rows: &[u8], alphabet: &[Value; 8]) -> Value {
    json!([
        version,
        rows.iter()
            .map(|&n| &alphabet[n as usize])
            .collect::<Vec<_>>()
    ])
}

fn output(rows: &[u8]) -> (Vec<u8>, Vec<[usize; 3]>) {
    let mut bytes = vec![];
    let mut marks = vec![];
    for (i, &x) in rows.iter().enumerate() {
        let label = LABELS[x as usize];
        if !label.is_empty() {
            marks.push([i, bytes.len(), label.len()]);
            bytes.extend_from_slice(label);
        }
    }
    (bytes, marks)
}

fn parameters(rows: &[u8]) -> Value {
    if rows.starts_with(&HEAD) {
        json!([b"alpha", 21, 21])
    } else {
        json!([])
    }
}

fn semantic(src: &Value, pin: &str, table: &Value) -> Value {
    let mut inputs = Vec::new();
    let mut nodes = Vec::new();
    let mut events = Vec::new();
    for (i, node) in src[1].as_array().unwrap().iter().enumerate() {
        if node[0] == 1 {
            inputs.push(&node[1]);
            nodes.push(json!([node[1], [], null]));
        } else {
            assert_eq!(node[0], 5);
            let id = node[1].as_u64().unwrap() as usize;
            nodes.push(json!([6, node[2], [id, table[id][2], events.last()]]));
            events.push(i);
        }
    }
    json!([45, pin, [inputs, nodes, events]])
}

fn defects(z: &mut Wire<{ 1 << 20 }>, src: &Value, args: &Value, cut: Cut) -> Vec<usize> {
    let mut sites = Vec::new();
    for site in [3, 5] {
        let mut altered = src.clone();
        if site == 3 {
            altered[1][4][2][1] = json!(1);
        } else {
            for row in &mut altered[1].as_array_mut().unwrap()[5..] {
                row[2][1] = json!(2);
            }
        }
        let graph = rust(&altered, args).unwrap();
        reassemble(&altered, &graph, cut);
        let leaf = &graph[0][1];
        assert_eq!(leaf[1].as_array().unwrap().len(), 6);
        for body in [&altered, leaf] {
            for request in [json!([45, body]), json!([61, body, args])] {
                assert_eq!(z.ask(request), json!([-1, 23, site]));
            }
        }
        sites.push(site);
    }
    sites
}

fn enumerate(alphabet: &[Value; 8], radix: usize, maximum: usize) -> [usize; 3] {
    let mut counts = [0; 3];
    for n in 1..=maximum {
        for mut value in 0..radix.pow(n as u32) {
            let mut rows = if radix == 2 { vec![] } else { HEAD.to_vec() };
            for _ in 0..n {
                rows.push((value % radix) as u8);
                value /= radix;
            }
            let src = source(2, &rows, alphabet);
            let args = parameters(&rows);
            let actual = rust(&src, &args);
            let cut = brute(2, &rows);
            check(&src, &args, &rows, cut, &actual);
            counts[cut.shape / 2] += 1;
        }
    }
    counts
}

fn streams() -> Vec<(u8, Vec<u8>)> {
    let anchored = |xs: Vec<u8>| [HEAD.as_slice(), &xs].concat();
    let mut cases = vec![
        (2, anchored(vec![2; 16])),
        (2, anchored([vec![2; 15], vec![3]].concat())),
        (2, anchored([2, 3].repeat(8))),
        (2, anchored([0, 2, 1, 3].repeat(5))),
        (2, anchored([3, 3, 2, 2, 3, 2].repeat(3))),
        (1, anchored(vec![2; 16])),
    ];
    for n in [1, 2, 8, 9, 10, 11, 12, 16, 20] {
        cases.push((2, vec![0; n]));
    }
    cases.extend([
        (2, vec![1, 0, 1, 0, 1]),
        (2, vec![0, 1, 0, 1, 0, 1, 0, 1, 0, 1, 0]),
        (2, [vec![0], vec![1; 16]].concat()),
        (2, [0, 1].repeat(9)),
        (2, [0, 0, 1, 0, 1].repeat(4)),
        (2, [1, 1, 1, 0, 1, 1, 0].repeat(3)),
        (2, [vec![1, 1, 0, 1], [1, 0, 0].repeat(5)].concat()),
        (2, [0, 0, 0, 0, 1, 0, 0, 0, 1, 0, 0, 1].repeat(2)),
        (1, vec![1; 24]),
        (2, vec![0; 4096]),
        (2, [0, 1, 1, 0].repeat(1024)),
        (2, [vec![0; 4095], vec![1]].concat()),
        (2, anchored(vec![3; 4091])),
    ]);
    cases
}

struct Trace {
    code: String,
    names: Vec<String>,
}

struct Trial<'a> {
    id: usize,
    v2: bool,
    rows: &'a [u8],
    src: &'a Value,
    cut: Cut,
    graph: usize,
    base: usize,
}

impl Trace {
    fn record(&mut self, t: Trial<'_>, data: &[u8], marks: &[[usize; 3]]) {
        let Trial {
            id,
            v2,
            rows,
            src,
            cut,
            graph,
            base,
        } = t;
        let slot = marks
            .iter()
            .map(|[i, p, w]| format!("({i},{p},{w})"))
            .collect::<Vec<_>>()
            .join(",");
        writeln!(self.code, "def input{id} : List Nat := {rows:?}").unwrap();
        writeln!(
            self.code,
            "theorem search{id} : measure {v2} input{id} = {:?} := by decide +kernel",
            cut.fields()
        )
        .unwrap();
        writeln!(self.code,"theorem reply{id} : execute event draw {v2} input{id} {graph} {base} = ⟨{data:?},[{slot}]⟩ := by rw [equivalent]; decide +kernel").unwrap();
        self.names
            .extend([format!("``search{id}"), format!("``reply{id}")]);
        if v2 {
            writeln!(self.code,"theorem serial{id} : restored true input{id} = {:?} := by rw [preserved]; decide +kernel",to_vec(src).unwrap()).unwrap();
            self.names.push(format!("``serial{id}"));
        }
    }
}

fn main() {
    let full = env::args().nth(1).unwrap() == "1";
    let pick = env::args().nth(2).and_then(|s| s.parse::<usize>().ok());
    let alphabet = tokens();
    let table: Value = from_slice(include_bytes!("../table.json")).unwrap();
    let suite = streams();
    let mut evidence = Value::Null;
    let mut results = Vec::new();
    let mut selection = [0; 2];
    let mut shapes = [0; 3];
    let mut trace = Trace {
        code: "import Examples\nopen Repack Factor Factor.Examples\n".to_owned(),
        names: vec![],
    };
    let mut z: Wire<{ 1 << 20 }> = Wire::open();
    let mut alias = None;
    let mut stale = 0;
    let mut faults = Vec::new();
    let mut graphs = 0;
    for (id, (v, rows)) in suite.iter().enumerate() {
        let src = source(*v, rows, &alphabet);
        let args = parameters(rows);
        let cut = brute(*v, rows);
        let actual = rust(&src, &args);
        check(&src, &args, rows, cut, &actual);
        shapes[cut.shape / 2] += 1;
        let pin = signature(&json!([1, table, src]));
        let original = semantic(&src, &pin, &table);
        assert_eq!(z.ask(json!([45, src])), original);
        graphs += 1;
        let (bytes, marks) = output(rows);
        let reply = json!([46, bytes, marks]);
        let digest = signature(&reply);
        let flat = json!([46, pin, src, args]);
        let size = to_vec(&flat).unwrap().len();
        assert_eq!(z.ask(flat.clone()), reply);
        let mut graph = 0;
        let mut selected = flat;
        let mut taken = size;
        if let Some(g) = &actual {
            reassemble(&src, g, cut);
            let leaf = &g[0][1];
            let id = signature(&json!([1, table, leaf]));
            let kept = semantic(leaf, &id, &table);
            assert_eq!(z.ask(json!([45, leaf])), kept);
            assert_eq!(kept[2][0], original[2][0]);
            for field in [1, 2] {
                let prefix = kept[2][field].as_array().unwrap();
                assert_eq!(
                    prefix,
                    &original[2][field].as_array().unwrap()[..prefix.len()]
                );
            }
            graphs += 1;
            graph = to_vec(g).unwrap().len();
            assert!(graph + 5 <= 1 << 20);
            let key = signature(&json!([1, table, [58, g]]));
            let packed = json!([58, key, g, [3, pin]]);
            let length = to_vec(&packed).unwrap().len();
            assert_eq!(length, graph + 143);
            assert_eq!(
                z.ask(json!([58, g])),
                json!([58, marks.len(), bytes.len(), key])
            );
            assert_eq!(z.ask(packed.clone()), reply);
            if length < size {
                selected = packed;
                taken = length;
            }
        }
        let result = json!([61, selected, [size, taken], pin, digest]);
        assert_eq!(z.ask(json!([61, src, args])), result);
        if let Some(g) = &actual {
            assert_eq!(z.ask(json!([61, g])), result);
        }
        if id == 0 {
            faults = defects(&mut z, &src, &args, cut);
            assert_eq!(selected[0], 58);
            alias = Some((selected.clone(), reply.clone(), pin.clone()));
        }
        if id == 1 {
            let (mut other, previous, old_pin) = alias.take().unwrap();
            assert_eq!(previous, reply);
            assert_ne!(old_pin, pin);
            assert_eq!(selected[0], 46);
            other[3][1] = json!(pin);
            assert_eq!(z.ask(other), json!([-1, 31, 0]));
            let mut bad = selected.clone();
            bad[1] = json!(old_pin);
            assert_eq!(z.ask(bad), json!([-1, 31, 0]));
            stale += 2;
        }
        selection[usize::from(selected[0] == 58)] += 1;
        let summary = json!([
            id,
            v,
            rows.len(),
            cut.fields(),
            graph,
            size,
            taken,
            selected[0],
            pin,
            digest
        ]);
        if pick == Some(id) {
            evidence = summary.clone();
        }
        results.push(summary);
        if full && rows.len() <= 25 {
            trace.record(
                Trial {
                    id,
                    v2: *v == 2,
                    rows,
                    src: &src,
                    cut,
                    graph,
                    base: size,
                },
                &bytes,
                &marks,
            );
        }
    }
    let calls = z.calls;
    drop(z);
    assert_eq!(pick.is_none(), evidence.is_null());
    if full {
        writeln!(
            trace.code,
            "run_cmd Rewards.audit [{}]",
            trace.names.join(",")
        )
        .unwrap();
        fs::write(env::var_os("FACTOR_TRACE").unwrap(), trace.code).unwrap();
    }
    let binary = enumerate(&alphabet, 2, if full { 12 } else { 7 });
    let ternary = enumerate(&alphabet, 3, if full { 8 } else { 4 });
    let data = json!({"binary":binary,"ternary":ternary,"paired":calls,"cases":results.len(),
        "graphs":graphs,"faults":faults,"selection":selection,"shapes":shapes,"stale":stale,"digest":signature(&json!(results)),
        "evidence":evidence,"rows":results});
    println!("{data}");
}
