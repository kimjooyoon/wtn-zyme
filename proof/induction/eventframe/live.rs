use super::*;
use std::{collections::BTreeSet, fmt::Write};

type Label = (u64, u64, u64, u64, u64, Vec<u64>);

fn compact<T: PartialEq>(items: &[T], render: impl Fn(&T) -> String) -> String {
    let mut parts = vec![];
    let mut rest = items;
    while let Some(first) = rest.first() {
        let n = rest.iter().take_while(|v| *v == first).count();
        let value = render(first);
        parts.push(if n == 1 {
            format!("[{value}]")
        } else {
            format!("List.replicate {n} {value}")
        });
        rest = &rest[n..];
    }
    if parts.is_empty() {
        "[]".into()
    } else {
        parts.join(" ++ ")
    }
}

fn events(xs: &[Event]) -> String {
    compact(xs, |[op, w, a, n]| format!("⟨{op},{w},{a},{n}⟩"))
}

pub struct Proof {
    text: String,
    names: BTreeSet<String>,
    cases: usize,
    replays: usize,
    mask: u64,
}

impl Proof {
    fn fact(&mut self, name: String, claim: String) {
        assert!(self.names.insert(name.clone()));
        writeln!(self.text, "theorem {name} : {claim}").unwrap();
    }

    pub fn new(config: &Value, products: &[Product], seed: &[Event], qs: &[Event]) -> Self {
        let [mask, w, x, a, b, c, d, _, step, _]: [u64; 10] =
            from_value(config["access"].clone()).unwrap();
        let mut out = Self {
            text: format!(
                "import EventCaseAudit\nnamespace EventFrame\ndef seed : List Book.Event := {}\ndef queries0 : List Book.Event := {}\ndef viewer : Scope := ⟨3,(0,65535),(0,65535),(0,65535),0⟩\ndef writer (m : Nat) : Scope := ⟨m,({w},{x}),({a},{b}),({c},{d}),{step}⟩\n",
                events(seed),
                events(qs)
            ),
            names: BTreeSet::new(),
            cases: 0,
            replays: 0,
            mask,
        };
        out.fact(
            "permitted".into(),
            "authorize viewer true queries0 = none := by decide +kernel".into(),
        );
        for (i, p) in products.iter().enumerate() {
            let image = p.plan.artifact();
            let code: Rows = from_value(image[2].clone()).unwrap();
            let roots: Rows = from_value(image[3].clone()).unwrap();
            let nodes: Vec<Label> = from_value(image[5][2].clone()).unwrap();
            let sinks: Vec<u64> = from_value(image[5][3].clone()).unwrap();
            let version = if p.plan.arity() > 0
                || code.iter().any(|op| op[0] > 35)
                || roots.iter().any(|r| r[0] == 9)
            {
                4
            } else {
                1
            };
            assert_eq!(
                image,
                json!([version, [], code, roots, [], [1, 0, nodes, sinks]])
            );
            writeln!(
                out.text,
                "def q{i} : Zyme.Packet := ⟨{:?},{:?},{},{code:?},{roots:?},{nodes:?},{sinks:?}⟩",
                p.job,
                p.code,
                p.plan.arity()
            )
            .unwrap();
            out.fact(
                format!("cert{i}"),
                format!("Zyme.check q{i} = some () := by decide +kernel"),
            );
        }
        out
    }

    pub fn response(&mut self, i: usize, p: usize, rows: &Rows, output: &R<Vec<Event>>) {
        let groups = rows
            .chunks(LANES)
            .map(|block| compact(block, |row| format!("{row:?}")))
            .collect::<Vec<_>>()
            .join(",");
        writeln!(self.text, "def groups{i} : List Lanes.Rows := [{groups}]").unwrap();
        let actual = match output {
            Ok(es) => {
                writeln!(
                    self.text,
                    "def events{i} : List Book.Event := {}",
                    events(es)
                )
                .unwrap();
                format!("(.inr events{i})")
            }
            Err((c, j)) => format!("(.inl ({c},{j}))"),
        };
        self.fact(format!("case{i}"),format!("Compared q{p} groups{i} {actual} := compared cert{p} (by decide +kernel) (by decide +kernel)"));
        if output.is_ok() {
            self.fact(
                format!("generated{i}"),
                format!("Generated q{p} groups{i}.flatten events{i} := admitted case{i}"),
            );
        }
        self.cases += 1;
    }

    pub fn record(
        &mut self,
        i: usize,
        spec: &Value,
        before: &Observation,
        receipts: &[Receipt],
        writes: &[Event],
        after: &Observation,
    ) {
        let p = index(&spec["p"]);
        let mask = spec["mask"].as_u64().unwrap_or(self.mask);
        if i == 0 {
            writeln!(self.text, "def prior : List Book.Row := {:?}", before.rows).unwrap();
            self.fact(
                "before0".into(),
                "visible seed queries0 = prior := by decide +kernel".into(),
            );
        }
        if receipts.is_empty() {
            let (code, j) = if let Some(denied) = spec.get("denied") {
                let j = index(denied);
                self.fact(
                    format!("blocked{i}"),
                    format!(
                        "authorize (writer {mask}) false events{i} = some {j} := by decide +kernel"
                    ),
                );
                (18, j)
            } else {
                (index(&spec["fault"][0]), index(&spec["fault"][1]))
            };
            let rhs = if code == 18 {
                format!("simp only [deliver,blocked{i}]")
            } else {
                "rfl".into()
            };
            self.fact(format!("idle{i}"),format!("∀ s : Book.State, deliver s (writer {mask}) false (streamed q{p} groups{i}) = (s,.inl ({code},{j})) := by intro s; rw [case{i}.streamed]; {rhs}"));
            assert_eq!(before, after);
        } else {
            writeln!(
                self.text,
                "def kept{i} : List Book.Event := {}",
                events(writes)
            )
            .unwrap();
            writeln!(
                self.text,
                "def receipts{i} : List Book.Row := {:?}",
                receipts
            )
            .unwrap();
            writeln!(
                self.text,
                "def after{i} : List Book.Row := {:?}",
                after.rows
            )
            .unwrap();
            self.fact(
                format!("allowed{i}"),
                format!("authorize (writer {mask}) false events{i} = none := by decide +kernel"),
            );
            self.fact(format!("replay{i}"),format!("Replay seed events{i} kept{i} queries0 prior receipts{i} after{i} := replayed permitted before0 (by decide +kernel) (by decide +kernel) (by decide +kernel)"));
            self.replays += 1;
        }
    }

    pub fn finish(mut self, config: &Value) -> Value {
        let live = self.names.len();
        let groups = config["kernel"].as_object().unwrap();
        for (unit, expected) in groups {
            assert!(unit.chars().all(|ch| ch.is_ascii_alphabetic()));
            let src =
                fs::read_to_string(format!("proof/induction/eventframe/{unit}.lean")).unwrap();
            let names = src
                .lines()
                .filter_map(|line| line.strip_prefix("theorem "))
                .map(|line| line.split_ascii_whitespace().next().unwrap())
                .collect::<Vec<_>>();
            assert_eq!(json!(names), *expected);
            for n in names {
                assert!(n.chars().all(|ch| ch.is_ascii_alphanumeric() || ch == '_'));
                assert!(self.names.insert(n.into()));
            }
        }
        let all = self
            .names
            .iter()
            .map(|n| format!("``EventFrame.{n}"))
            .collect::<Vec<_>>()
            .join(",");
        writeln!(self.text, "run_cmd Lanes.audit [{all}]\nend EventFrame").unwrap();
        fs::write(env::var_os("EVENT_CASES").unwrap(), self.text).unwrap();
        json!({"theorems":self.names.len(),"live":live,"cases":self.cases,"replays":self.replays})
    }
}

pub fn stress(agent: &mut Agent, constant: &Product, config: &Value) -> Value {
    let mut body = vec![vec![10, 0], vec![10, 1]];
    for i in 2..61 {
        body.push(vec![32, i - 1, 1]);
    }
    body.extend([vec![48, 0], vec![48, 1], vec![48, 2], vec![48, 60]]);
    let p = Product::new(agent, &json!([1, 0, [], body]));
    let size = list(&p.plan.graph()[2]).len();
    assert_eq!(size, 65);
    let budget = index(&config["limits"]["nodes_times_count"]);
    let last = budget / size;
    assert_eq!(
        config["extended"]["priority_cases"],
        json!({"nodes":size,"row_budget":[last,last+1],"first_fault":63,"row_limit":[MAX_EVENTS,MAX_EVENTS+1]})
    );
    let k = p.plan.kernel().unwrap();
    assert_eq!(k.check_events(last), Ok(()));
    assert_eq!(k.check_events(last + 1), Err((4, last + 1)));
    let mut xs = vec![[0, 1]; last + 1];
    xs[63] = [0, u64::MAX];
    for (n, expected) in [(last, (7, 63)), (last + 1, (4, last + 1))] {
        let (frames, fast) = parse(&json!([3, REV, p.code, &xs[..n]]), 3, Some(REV));
        assert!(fast);
        assert_eq!(frames.err(), Some(expected));
    }
    assert_eq!(config["limits"]["events"], MAX_EVENTS);
    let rows = vec![Vec::<u64>::new(); MAX_EVENTS + 1];
    for n in [MAX_EVENTS, MAX_EVENTS + 1] {
        let (data, fast) = parse(&json!([1, REV, constant.code, &rows[..n]]), 1, Some(REV));
        if n == MAX_EVENTS {
            assert!(fast);
            let es = data.unwrap();
            assert_eq!(es.len(), n);
            assert!(es.iter().all(|e| *e == [2, 1, 0, 3]));
        } else {
            assert!(!fast);
            assert_eq!(data.err(), Some((4, n)));
        }
    }
    json!({"events":MAX_EVENTS,"nodes":size,"last":last,"overrides":[[7,63],[4,last+1]],"frames":4})
}
