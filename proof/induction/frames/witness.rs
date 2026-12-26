use super::{Proof, Value};
use std::fmt::Write;

fn numeric(v: &Value) -> bool {
    v.is_u64() || v.as_array().is_some_and(|xs| xs.iter().all(numeric))
}

fn list(v: &Value, emit: impl FnMut(&Value) -> String) -> String {
    v.as_array()
        .unwrap()
        .iter()
        .map(emit)
        .collect::<Vec<_>>()
        .join(",")
}

fn answer(reply: &Value) -> String {
    if reply[0] == -1 {
        assert!(reply[1].is_u64() && reply[2].is_u64());
        return format!(".inl ({},{})", reply[1], reply[2]);
    }
    assert!(numeric(reply));
    let entries = list(&reply[5], |entry| {
        assert_eq!(entry.as_array().unwrap().len(), 3);
        format!(
            "⟨{},⟨{}⟩,{}⟩",
            entry[0],
            list(&entry[1], Value::to_string),
            entry[2]
        )
    });
    format!(
        ".inr (⟨{},{},{}⟩,[{entries}])",
        reply[1], reply[2], reply[3]
    )
}

pub struct Kernel {
    source: String,
    names: Vec<String>,
}

impl Kernel {
    pub fn new(direct: bool) -> Self {
        let dependency = if direct { "Evidence" } else { "Audit" };
        Self {
            source: format!("import {dependency}\nimport Rewards\nopen Adaptive\n"),
            names: vec![],
        }
    }

    fn theorem(&mut self, name: String, statement: String) {
        writeln!(self.source, "theorem {name} : {statement}").unwrap();
        self.names.push(format!("``{name}"));
    }

    pub fn packet(&mut self, key: usize, kind: Proof, spec: &Value, job: &Value, code: &Value) {
        let plan = &code[1];
        let dag = &plan[5];
        let (cells, src, arity) = (&spec[5][3], &job[1], &job[2]);
        let (instructions, roots) = (&plan[2], &plan[3]);
        for v in [spec, cells, src, arity, instructions, roots, dag] {
            assert!(numeric(v));
        }
        let labels = list(&dag[2], |row| format!("({})", list(row, Value::to_string)));
        writeln!(self.source,"def q{key} : Zyme.Packet := ⟨{cells},{src},{arity},{instructions},{roots},[{labels}],{}⟩",dag[3]).unwrap();
        self.theorem(
            format!("valid{key}"),
            format!("Zyme.check q{key} = some () := by decide +kernel"),
        );
        if kind != Proof::Adaptive {
            assert_eq!(
                &spec.as_array().unwrap()[..3],
                &[Value::from(1), Value::from(4), Value::Array(vec![])]
            );
        }
        if kind == Proof::Direct {
            let mask = &spec[3];
            self.theorem(
                format!("hot{key}"),
                format!("Direct.detects q{key} 4 [] {mask} = true := by decide +kernel"),
            );
            self.theorem(
                format!("any{key}"),
                format!(
                    "Direct.Preserved q{key} [] {mask} := (Direct.direct valid{key} hot{key}).2.2.2"
                ),
            );
        }
    }

    pub fn case(
        &mut self,
        n: usize,
        k: usize,
        kind: Proof,
        spec: &Value,
        rows: &Value,
        reply: &Value,
    ) {
        assert!(numeric(rows));
        let mask = spec[3].as_u64().unwrap();
        let view = spec[4].as_u64().unwrap();
        let credit = view == 1 && matches!(mask, 4 | 8 | 12);
        let expected = answer(reply);
        if kind == Proof::Adaptive {
            writeln!(self.source, "def expected{n} : Answer := {expected}").unwrap();
            let args = format!("q{k} {mask} {} {rows} expected{n}", spec[2]);
            let (claim, lemma) = if view == 0 {
                (
                    format!("Snapshot {args} Book.step compact"),
                    format!("receipt_case {args} valid{k}"),
                )
            } else if credit {
                (
                    format!("Snapshot {args} audited audited"),
                    format!("audit_case {args} valid{k} (by decide +kernel)"),
                )
            } else {
                (
                    format!("CachedSnapshot {args}"),
                    format!("mixed_case {args} valid{k}"),
                )
            };
            self.theorem(
                format!("witness{n}"),
                format!("{claim} := {lemma} (by decide +kernel)"),
            );
            return;
        }
        let events = list(rows, |e| format!("⟨{}⟩", list(e, Value::to_string)));
        writeln!(
            self.source,
            "def xs{n} : List Book.Event := [{events}]\ndef r{n} : Answer := {expected}"
        )
        .unwrap();
        let args = format!("q{k} {mask} [] (xs{n}.map Direct.wire) r{n}");
        let call = format!("valid{k} hot{k}");
        let (claim, lemma) = if kind == Proof::Necessary {
            (
                format!(
                    "Direct.detects q{k} 4 [] {mask} = false ∧ Snapshot {args} Book.step compact ∧ Direct.fast Book.step {{}} {mask} xs{n} ≠ r{n}"
                ),
                format!("necessary valid{k} (by decide +kernel)"),
            )
        } else if view == 0 {
            (
                format!(
                    "Snapshot {args} Book.step compact ∧ Direct.fast compact {{}} {mask} xs{n} = r{n}"
                ),
                format!("receipt {call}"),
            )
        } else if credit {
            (
                format!(
                    "Snapshot {args} audited audited ∧ Direct.fast projected 0 {mask} xs{n} = r{n}"
                ),
                format!("credit {call} (by decide +kernel)"),
            )
        } else {
            (
                format!(
                    "CachedSnapshot {args} ∧ ∀ b, Direct.fast (cacheEngine b) {{}} {mask} xs{n} = r{n}"
                ),
                format!("mixed {call}"),
            )
        };
        self.theorem(
            format!("result{n}"),
            format!("{claim} := Direct.{lemma} (by decide +kernel) (by decide +kernel)"),
        );
    }

    pub fn finish(mut self) -> String {
        writeln!(
            self.source,
            "run_cmd Rewards.audit [{}]",
            self.names.join(",")
        )
        .unwrap();
        self.source
    }
}
