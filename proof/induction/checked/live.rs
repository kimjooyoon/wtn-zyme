use super::*;
use serde_json::from_value;
use std::{collections::BTreeMap, fmt::Write, fs};

type Label = (u64, u64, u64, u64, u64, Vec<u64>);

fn answer(x: &Value) -> String {
    if let Some(b) = x.as_bool() {
        format!(".bit {b}")
    } else {
        format!(".num {}", number(x))
    }
}

fn tests(rows: &[Value]) -> String {
    let parts = rows
        .chunks(32)
        .map(|xs| {
            let items = xs
                .iter()
                .map(|x| {
                    let args: Vec<u64> = from_value(x[0].clone()).unwrap();
                    format!("⟨{args:?},{}⟩", answer(&x[1]))
                })
                .collect::<Vec<_>>();
            format!("[{}]", items.join(","))
        })
        .collect::<Vec<_>>();
    format!("List.flatten [{}]", parts.join(","))
}

fn observed(value: &Value, boolean: bool) -> String {
    if value[0] == -1 {
        assert_eq!(value[1], 7);
        "none".into()
    } else {
        let y = number(&value[1]);
        if boolean {
            assert!(y <= 1);
            format!("(some (.bit {}))", y != 0)
        } else {
            format!("(some (.num {y}))")
        }
    }
}

pub struct Proof {
    agent: Agent,
    text: String,
    declarations: BTreeMap<String, String>,
    names: Vec<String>,
    searches: usize,
    reports: usize,
    misses: usize,
    exhausted: usize,
    issued: usize,
}

impl Proof {
    pub fn new() -> Self {
        Self{
            agent:Agent::open(None).unwrap(),
            text:"import CheckedAudit\nnamespace Refine\nset_option maxRecDepth 8192\nset_option maxHeartbeats 3000000\n".into(),
            declarations:BTreeMap::new(),names:vec![],searches:0,reports:0,misses:0,exhausted:0,issued:0,
        }
    }

    fn define(&mut self, ty: &str, body: String) -> String {
        let key = format!("{ty} := {body}");
        if let Some(name) = self.declarations.get(&key) {
            return name.clone();
        }
        let name = format!("witness{}", self.declarations.len());
        writeln!(self.text, "def {name} : {key}").unwrap();
        self.declarations.insert(key, name.clone());
        name
    }

    fn fact(&mut self, claim: String) -> String {
        let name = format!("evidence{}", self.names.len());
        writeln!(self.text, "theorem {name} {claim}").unwrap();
        self.names.push(format!("\x60\x60{name}"));
        name
    }

    fn packet(&mut self, p: &Product) -> String {
        let a = p.plan.artifact();
        let job = &p.job;
        let code: Vec<Vec<u64>> = from_value(a[2].clone()).unwrap();
        let roots: Vec<Vec<u64>> = from_value(a[3].clone()).unwrap();
        let labels: Vec<Label> = from_value(a[5][2].clone()).unwrap();
        let sinks: Vec<u64> = from_value(a[5][3].clone()).unwrap();
        assert_eq!(a, json!([4, [], code, roots, [], [1, 0, labels, sinks]]));
        self.define(
            "Zyme.Packet",
            format!(
                "⟨{job:?},{:?},{},{code:?},{roots:?},{labels:?},{sinks:?}⟩",
                p.src,
                p.plan.arity()
            ),
        )
    }

    pub fn compare(&mut self, t: &Trial, cfg: &Value) {
        if t.raw[0] != 35 {
            return;
        }
        let mut h = t.seed.clone();
        let mut left = t.budget;
        let checks = if t.xs.len() > 32 {
            let parts =
                t.xs.chunks(32)
                    .map(|rows| self.define("Tests", tests(rows)))
                    .collect::<Vec<_>>();
            self.define("Tests", format!("List.flatten [{}]", parts.join(",")))
        } else {
            self.define("Tests", tests(&t.xs))
        };
        let seed = self.define("Tests", tests(&h));
        let mut repairs = vec![];
        let mut final_packet = None;
        let log = list(&t.raw[1]);
        for (i, round) in log.iter().enumerate() {
            let r = self
                .agent
                .request(&json!([33, h, cfg["constants"], cfg["operators"], left]))
                .unwrap();
            self.searches += 1;
            assert_eq!(r[0], 33);
            assert_eq!(r[1], round[0]);
            let tried = attempts(&r[1]).unwrap();
            let last = i + 1 == log.len();
            if r[2][0] == -1 {
                assert!(last && round[1].is_null() && round[2].is_null());
                assert_eq!(r[2], t.raw[2]);
                self.exhausted += 1;
                break;
            }
            assert_eq!(r[2][1], tried);
            assert_eq!(r[2][3], round[1]);
            let p = Product::build(&h, &r[2]).unwrap();
            let result = p.review(&t.xs);
            let packet = self.packet(&p);
            let trained = self.define("Tests", tests(&h));
            self.reports += 1;
            let cert = self.fact(format!(
                ": certify {packet} {trained} = true := by decide +kernel"
            ));
            if round[2].is_null() {
                assert!(last);
                assert_eq!(r[2], t.raw[2]);
                result.unwrap();
                let pass = self.fact(format!(
                    ": review (stage {packet} {trained}) {checks} = .pass {} := by decide +kernel",
                    t.xs.len()
                ));
                final_packet = Some((packet, tried, cert, pass));
                self.issued += 1;
                break;
            }
            self.misses += 1;
            let pos = number(&round[2][0]) as usize;
            let got = &round[2][1];
            assert_eq!(result.err(), Some(Reject::Mismatch(pos, got.clone())));
            let seen = observed(got, p.boolean);
            let mut next = h.clone();
            next.push(t.xs[pos].clone());
            let saved = if h.len() == 16 {
                "none".into()
            } else {
                format!("(some {})", self.define("Tests", tests(&next)))
            };
            let bad=self.fact(format!(": review (stage {packet} {trained}) {checks} = .miss {pos} {seen} {saved} := by decide +kernel"));
            self.fact(format!(
                "(c : Saved) : commitChecked c {packet} {trained} {checks} = c := skipped {bad}"
            ));
            if last {
                assert!(h.len() == 16 || tried == left);
                break;
            }
            h = next;
            left -= tried;
            repairs.push(format!("⟨{packet},{tried},{pos},{seen}⟩"));
        }
        let path = self.define("List Repair", format!("[{}]", repairs.join(",")));
        let history = self.define("Tests", tests(&h));
        let budget = t.budget;
        let rebuilt=self.fact(format!(": rebuild {checks} {path} {seed} {budget} = some ({history},{left}) := by decide +kernel"));
        if let Some((p, cost, cert, pass)) = final_packet {
            assert_eq!(t.raw[2][0], 24);
            self.fact(format!("(c : Saved) : Issued c (admit c {seed} {checks} {budget} {path} (some ({p},{cost}))) {seed} {checks} {budget} {path} {p} {cost} {history} := confirmed {rebuilt} (by decide +kernel) ⟨⟨{cert},by decide +kernel⟩,{pass}⟩"));
        } else {
            assert_eq!(t.raw[2][0], -1);
            self.fact(format!("(c : Saved) : admit c {seed} {checks} {budget} {path} none = c := no_finalist _ _ _ _ _"));
        }
    }

    pub fn finish(mut self) -> Value {
        writeln!(
            self.text,
            "run_cmd inspectProofs [{}]\nend Refine",
            self.names.join(",")
        )
        .unwrap();
        fs::write(env::var_os("CHECKED_CASES").unwrap(), self.text).unwrap();
        json!({"live":self.names.len(),"searches":self.searches,"reports":self.reports,"misses":self.misses,"exhausted":self.exhausted,"model_admissions":self.issued})
    }
}
