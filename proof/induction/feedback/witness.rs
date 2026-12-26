use super::{Input, Value};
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

fn trace(report: &Value) -> String {
    assert!(numeric(report));
    let t = &report[1];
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
    format!("⟨{},⟨{},[{entries}],{verdict}⟩⟩", report[0], t[0])
}

pub struct Witness {
    body: String,
    names: Vec<String>,
}

impl Witness {
    pub fn new() -> Self {
        Self {
            body: "import Cut\nopen Adaptive\n".into(),
            names: vec![],
        }
    }

    fn theorem(&mut self, name: String, claim: String) {
        writeln!(self.body, "theorem {name} : {claim}").unwrap();
        self.names.push(format!("``{name}"));
    }

    pub fn packet(&mut self, key: usize, spec: &Value, job: &Value, artifact: &Value) {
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

    pub fn case(
        &mut self,
        i: usize,
        key: usize,
        spec: &Value,
        rows: &[Input],
        ceiling: usize,
        report: &Value,
    ) {
        let terms = rows
            .iter()
            .map(|r| match r {
                Ok(row) => format!(".inr {row:?}"),
                Err((code, at)) => format!(".inl ({code},{at})"),
            })
            .collect::<Vec<_>>()
            .join(",");
        writeln!(self.body, "def rows{i} : List Scan.Input := [{terms}]").unwrap();
        writeln!(
            self.body,
            "def r{i} : Feedback.Report Nat := {}",
            trace(report)
        )
        .unwrap();
        let audited = spec[4].as_u64().unwrap() % 2 == 1;
        let credit = audited && matches!(spec[3].as_u64().unwrap(), 4 | 8 | 12);
        let base = if audited { "audited" } else { "Book.step" };
        let config = format!("q{key} p{key}");
        let meter = format!("(Feedback.meter {ceiling})");
        let tail = format!("seed{key} 0 rows{i}");
        let args = format!("{config} {base} {meter} {{}} {tail} r{i}");
        let equality = format!("{meter} {{}} {tail} = r{i}");
        let mut proof = format!("valid{key} config{key} (by decide +kernel)");
        let (lemma, mut also) = if audited {
            (
                "mixed",
                format!("(∀ b, Feedback.execute {config} (cacheEngine b) {equality})"),
            )
        } else {
            (
                "receipts",
                format!("Feedback.execute {config} compact {equality}"),
            )
        };
        let lemma = if credit {
            proof.push_str(" (by decide +kernel)");
            write!(
                also,
                " ∧ Feedback.execute {config} Direct.creditCell {meter} 0 {tail} = r{i}"
            )
            .unwrap();
            "credits"
        } else {
            lemma
        };
        self.theorem(
            format!("result{i}"),
            format!(
                "Feedback.Matches {args} ∧ {also} := Feedback.{lemma} {proof} (by decide +kernel)"
            ),
        );
        let verdict = &report[1][2];
        if !rows.is_empty() && verdict[0] == 0 {
            self.theorem(format!("decisive{i}"),format!("Feedback.DecisiveMatch {args} := Feedback.cut (f:=({},{})) result{i}.1 (by decide +kernel) (by decide +kernel)",verdict[1],verdict[2]));
        }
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
