use super::{
    Input, Value,
    stream::{Witness, inputs, trace},
};
use std::fmt::Write;

impl Witness {
    pub fn case(
        &mut self,
        i: usize,
        key: usize,
        spec: &Value,
        rows: &[Input],
        ceiling: usize,
        report: &Value,
    ) {
        let terms = inputs(rows);
        writeln!(self.body, "def rows{i} : List Scan.Input := [{terms}]").unwrap();
        writeln!(
            self.body,
            "def r{i} : Feedback.Report Nat := ⟨{},{}⟩",
            report[0],
            trace(&report[1])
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
}
