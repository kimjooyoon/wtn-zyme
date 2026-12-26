use super::{
    Value,
    fixtures::{Case, bound},
    stream::{Witness, inputs, trace},
};
use std::fmt::Write;

impl Witness {
    pub fn sample(&mut self, key: usize, n: usize, spec: &Value, case: &Case, observed: &Value) {
        let (rows, stop) = case;
        let mask = spec[3].as_u64().unwrap();
        let view = spec[4].as_u64().unwrap();
        let sink = stop.map_or_else(
            || "(fun _ => none)".into(),
            |j| format!("Scan.rejectAt {j} (91,53)"),
        );
        writeln!(
            self.body,
            "def rows{n} : List Scan.Input := [{}]",
            inputs(rows)
        )
        .unwrap();
        writeln!(self.body, "def sink{n} : Scan.Sink := {sink}").unwrap();
        writeln!(
            self.body,
            "def observed{n} : Scan.Trace := {}",
            trace(observed)
        )
        .unwrap();
        let audit = view % 2 == 1;
        let engine = if audit { "audited" } else { "Book.step" };
        let args = format!("q{key} {engine} {{}} {mask} {view} sink{n} rows{n} observed{n}");
        let eq = format!("{mask} {view} sink{n} {{}} rows{n} = observed{n}");
        let mut proof = format!("valid{key} hot{key}");
        let (lemma, also) = match (audit, mask) {
            (false, _) => ("receipt", format!("Scan.scan compact 11 {eq}")),
            (true, 255) => ("mixed", format!("∀ b, Scan.scan (cacheEngine b) 8 {eq}")),
            (true, 4 | 8 | 12) => {
                proof.push_str(" (by decide +kernel)");
                (
                    "credits",
                    format!(
                        "(∀ b, Scan.scan (cacheEngine b) 8 {eq}) ∧ Scan.scan Direct.creditCell 8 {mask} {view} sink{n} 0 rows{n} = observed{n}"
                    ),
                )
            }
            _ => unreachable!(),
        };
        self.theorem(format!("result{n}"),format!("Scan.Agreement {args} ∧ ({also}) := Scan.{lemma} {proof} (by decide +kernel) (by decide +kernel)"));
        let status = &observed[2];
        if !rows.is_empty() && status[0] == 0 {
            self.theorem(format!("failure{n}"),format!("Scan.FaultProof {args} ({},{}) := Scan.certify valid{key} hot{key} (by decide +kernel) result{n}.1 (by decide +kernel) (by decide +kernel)",status[1],status[2]));
        }
    }

    pub fn boundary(&mut self, key: usize, spec: &Value, full: &Value, cap: &Value) {
        let mask = spec[3].as_u64().unwrap();
        let view = spec[4].as_u64().unwrap();
        let ev = bound(mask);
        let event = format!("⟨{},{},{},{}⟩", ev[0], ev[1], ev[2], ev[3]);
        let engine = if view == 2 { "Book.step" } else { "audited" };
        let args = format!("q{key} {engine} {{}} {mask} {view} (Scan.rejectAt 0 (91,53))");
        let frame = format!(
            "Scan.Agreement {args} (List.replicate Book.limit (.inr {ev:?})) {}",
            trace(full)
        );
        let proof = format!("valid{key} hot{key} (by decide +kernel)");
        let claim = if matches!(mask, 4 | 8) {
            format!(
                "{frame} ∧ Book.limit * {} < UInt64.size := Scan.credit_limit {proof} (by decide +kernel) (e:={event}) (by decide +kernel) (by decide +kernel) (by decide +kernel) _",
                ev[3]
            )
        } else {
            format!(
                "{frame} := Scan.full {proof} (by decide +kernel) {} _",
                view == 3
            )
        };
        self.theorem(format!("full{key}"), claim);
        let padded = format!(
            "{args} (Scan.padded {event} Book.limit (.inl (88,72))) {}",
            trace(cap)
        );
        let checks =
            format!("{proof} (by decide +kernel) (by decide +kernel) (by decide +kernel) _ _ _");
        self.theorem(
            format!("cap{key}"),
            format!("Scan.Agreement {padded} := Scan.capped {checks}"),
        );
        self.theorem(
            format!("capFault{key}"),
            format!("Scan.FaultProof {padded} (4,Book.limit) := Scan.cap_certificate {checks}"),
        );
    }
}
