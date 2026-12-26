use super::{Agent, Flow, Input, Value, json};
use std::fmt::Write;

fn numeric(v: &Value) -> bool {
    v.is_u64() || v.as_array().is_some_and(|a| a.iter().all(numeric))
}

fn join(v: &Value) -> String {
    v.as_array()
        .unwrap()
        .iter()
        .map(Value::to_string)
        .collect::<Vec<_>>()
        .join(",")
}

pub fn trace(t: &Value) -> String {
    assert!(numeric(t));
    let entries = t[1]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| format!("⟨{},⟨{}⟩,{}⟩", c[0], join(&c[1]), c[2]))
        .collect::<Vec<_>>()
        .join(",");
    let v = &t[2];
    let verdict = match v[0].as_u64().unwrap() {
        0 => format!(".inl ({},{})", v[1], v[2]),
        1 => format!(".inr ⟨{},{},{},{}⟩", v[1], v[2], v[3], v[4]),
        _ => unreachable!(),
    };
    format!("⟨{},[{entries}],{verdict}⟩", t[0])
}

pub struct Witness {
    pub body: String,
    direct: bool,
    names: Vec<String>,
}

impl Witness {
    pub fn new(direct: bool) -> Self {
        let dependency = if direct { "First" } else { "Cut" };
        Self {
            direct,
            body: format!("import {dependency}\nopen Adaptive\n"),
            names: vec![],
        }
    }

    pub fn theorem(&mut self, name: String, claim: String) {
        writeln!(self.body, "theorem {name} : {claim}").unwrap();
        self.names.push(format!("``{name}"));
    }

    fn packet(&mut self, key: usize, spec: &Value, job: &Value, artifact: &Value) {
        let dag = &artifact[5];
        let (width, seed, mask, view) = (&spec[1], &spec[2], &spec[3], &spec[4]);
        let (cells, src, arity) = (&spec[5][3], &job[1], &job[2]);
        let (code, roots) = (&artifact[2], &artifact[3]);
        for value in [width, seed, mask, view, cells, src, arity, code, roots, dag] {
            assert!(numeric(value));
        }
        let labels = dag[2]
            .as_array()
            .unwrap()
            .iter()
            .map(|row| format!("({})", join(row)))
            .collect::<Vec<_>>()
            .join(",");
        writeln!(
            self.body,
            "def q{key} : Zyme.Packet := ⟨{cells},{src},{arity},{code},{roots},[{labels}],{}⟩",
            dag[3]
        )
        .unwrap();
        if self.direct {
            assert_eq!(*width, 4);
            assert_eq!(*seed, json!([]));
            self.theorem(
                format!("valid{key}"),
                format!("Zyme.check q{key} = some () := by decide +kernel"),
            );
            self.theorem(
                format!("hot{key}"),
                format!("Direct.detects q{key} 4 [] {mask} = true := by decide +kernel"),
            );
            return;
        }
        writeln!(self.body, "def seed{key} : Book.Row := {seed}").unwrap();
        writeln!(
            self.body,
            "def p{key} : Feedback.Config := ⟨{width},{mask},{view}⟩"
        )
        .unwrap();
        self.theorem(
            format!("valid{key}"),
            format!("Zyme.check q{key} = some () := by decide +kernel"),
        );
        self.theorem(
            format!("config{key}"),
            format!("p{key}.valid q{key} seed{key} := by decide +kernel"),
        );
        self.theorem(
            format!("indirect{key}"),
            format!("Direct.detects q{key} {width} seed{key} {mask} = false := by decide +kernel"),
        );
    }

    pub fn finish(mut self) -> String {
        writeln!(
            self.body,
            "run_cmd Rewards.audit [{}]",
            self.names.join(",")
        )
        .unwrap();
        self.body
    }
}

pub fn inputs(rows: &[Input]) -> String {
    rows.iter()
        .map(|r| match r {
            Ok(row) => format!(".inr {row:?}"),
            Err((code, at)) => format!(".inl ({code},{at})"),
        })
        .collect::<Vec<_>>()
        .join(",")
}

pub struct Packet {
    pub flows: [Flow; 2],
    pub ids: Vec<u8>,
    pub arity: u64,
}

pub fn packet(
    agent: &mut Agent,
    key: usize,
    spec: &Value,
    witness: &mut Option<Witness>,
) -> Packet {
    let width = spec[1].as_u64().unwrap();
    let seed_len = spec[2].as_array().unwrap().len();
    let mask = spec[3].as_u64().unwrap();
    let view = spec[4].as_u64().unwrap();
    let credit = view % 2 == 1 && matches!(mask, 4 | 8 | 12);
    let ids: Vec<u8> = (0..8).filter(|&i| i != 4 || credit).collect();
    let package = agent.request(&json!([39, spec])).unwrap();
    assert_eq!(package.as_array().unwrap().len(), 4);
    let (pin, pack, graph) = (&package[1], &package[2], &package[3]);
    assert_eq!(package[0], 39);
    assert_eq!(graph[1], json!([width, seed_len, mask, view]));
    assert_eq!(graph[3], json!(ids));
    let job = agent.request(&json!([19, spec[5]])).unwrap();
    let src = &job[1];
    let arity = job[2].as_u64().unwrap();
    assert_eq!(job, json!([19, pack[6][3], arity, [], 0, []]));
    if width == 64 {
        assert_eq!(arity, if view == 0 { 139 } else { 136 });
    }
    let frame = agent.request(&json!([12, src])).unwrap();
    let artifact = &frame[1];
    let dag = &graph[2];
    assert_eq!(
        frame,
        json!([12, [artifact[0], [], artifact[2], artifact[3], [], dag]])
    );
    assert_eq!(agent.request(&json!([4, src])).unwrap(), json!([4, dag]));
    assert_eq!(&dag.as_array().unwrap()[..2], &[1, 0]);
    if let Some(w) = witness {
        w.packet(key, spec, &job, artifact);
    }
    let flows = [
        Flow::compile(spec).unwrap(),
        Flow::restore(pin, pack).unwrap(),
    ];
    assert_eq!(Flow::restore(&Value::Null, pack).err(), Some((31, 0)));
    for flow in &flows {
        assert_eq!(flow.strategies(), ids);
        assert_eq!(flow.select(), if credit { 4 } else { 2 });
    }
    Packet { flows, ids, arity }
}
