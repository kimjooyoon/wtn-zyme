use crate::{R, SPEC, ledger::Prefixes, wire};
use deals::{Claim, Ledger, Phase};
use lines::Name;
use serde_json::{Value, json};
use std::{collections::BTreeSet, sync::OnceLock};
use wtn_zyme::Kernel;

fn part(i: usize) -> &'static str {
    static WORDS: OnceLock<Vec<String>> = OnceLock::new();
    &WORDS.get_or_init(|| {
        let spec: Value = serde_json::from_slice(SPEC).unwrap();
        let encoded: Vec<Vec<u8>> = serde_json::from_value(spec["fragments"].clone()).unwrap();
        encoded
            .into_iter()
            .map(|item| String::from_utf8(item).unwrap())
            .collect()
    })[i]
}

fn phase(p: Phase) -> u64 {
    match p {
        Phase::Offered => 0,
        Phase::Cancelled => 1,
        Phase::Ignored => 2,
        Phase::Open => 3,
        Phase::Disputed => 4,
        Phase::Paid => 5,
        Phase::Refuted => 6,
        Phase::Lapsed => 7,
        Phase::Given => 8,
        Phase::Funding => 9,
    }
}

pub struct Engine<'a> {
    pub ledger: &'a Ledger,
    pub order: &'a [Name],
    pub heads: Prefixes,
    pub money: Kernel<'a>,
    pub classify: Kernel<'a>,
}

impl Engine<'_> {
    fn receipt(&mut self, id: &str, c: &Claim) -> R<Option<String>> {
        let [over, paid, fee] = self.money.apply(&[phase(c.phase), c.amount])? else {
            return Err((25, 0));
        };
        if *over == 0 {
            return Ok(None);
        }
        let mut line = format!(
            "{id} payer={} maker={} phase={} offered={} day={} amount={} paid={paid} fee={fee} judge={} proof={} content=",
            c.payer,
            c.by,
            c.phase_name(),
            c.offered,
            c.since,
            c.amount,
            c.judged_by,
            c.proof
        );
        if let Some(location) = c.content {
            line.push_str(&location.to_string())
        }
        Ok(Some(line))
    }

    pub fn export(&mut self, names: &[&str]) -> R<Value> {
        let mut output = format!("ledger={} bytes={}", self.heads.hash, self.heads.end);
        if names.is_empty() {
            output.push_str(&format!(" finished={}", self.order.len()))
        }
        let total = if names.is_empty() {
            self.order.len()
        } else {
            names.len()
        };
        for pos in 0..total {
            let id = if names.is_empty() {
                self.order[pos].clone()
            } else {
                Name::from(names[pos])
            };
            let Some(claim) = self.ledger.find(&id) else {
                return Ok(lines::fault(&format!("{}{id}", part(0))));
            };
            let Some(line) = self.receipt(&id, &claim)? else {
                return Ok(lines::fault(&format!("{id}{}", part(1))));
            };
            if output.len() + 1 + line.len() > wire::OUTPUT {
                return Err((4, pos));
            }
            output.push('\n');
            output.push_str(&line)
        }
        Ok(Value::String(output))
    }

    pub fn verify(&mut self, kept: &str) -> R<Value> {
        let mut rows = wire::records(kept);
        let h = match wire::header(rows.next().unwrap_or_default()) {
            Ok(header) => header,
            Err(reason) => return Ok(reason),
        };
        let (at, digest) = self.heads.get(h.bytes)?;
        let mut wrong = Vec::new();
        if at < h.bytes {
            wrong.push(format!("{}{at}", part(2)))
        } else if digest != h.hash {
            wrong.push(format!("{}{digest}", part(3)))
        }
        let mut seen = BTreeSet::new();
        for (n, entry) in rows.enumerate() {
            if n == wire::N {
                return Err((4, n));
            }
            let id = entry.split(' ').next().unwrap_or_default();
            let duplicate = !seen.insert(id);
            let claim = self.ledger.find(id);
            let actual = claim
                .as_ref()
                .map(|c| self.receipt(id, c))
                .transpose()?
                .flatten();
            let args = [
                duplicate,
                claim.is_some(),
                actual.is_some(),
                actual.as_deref() == Some(entry),
            ]
            .map(u64::from);
            let status = self.classify.apply(&args)?[0];
            if status == 0 {
                continue;
            }
            if status > 4 {
                return Err((25, n));
            }
            let mut message = format!("{}{id}", part(3 + status as usize));
            if status == 4 {
                let row = actual.ok_or((25, n))?;
                let provided = entry.split(' ').collect::<BTreeSet<_>>();
                for word in row.split(' ').filter(|k| !provided.contains(k)) {
                    message.push(' ');
                    message.push_str(word);
                }
            }
            wrong.push(message)
        }
        for id in self.order.iter().take(h.finished as usize) {
            if !seen.contains(id.as_str()) {
                wrong.push(format!("{}{id}", part(8)))
            }
        }
        if wrong.is_empty() {
            Ok(json!({"ok":true}))
        } else {
            Ok(json!({"error":"differs","found":wrong}))
        }
    }
}

pub fn good(v: &Value) -> bool {
    v.get("error").is_none()
}

#[cfg(test)]
mod tests {
    use super::*;
    use wtn_zyme::compile;

    #[test]
    fn claim_totals() {
        let spec: Value = serde_json::from_slice(SPEC).unwrap();
        let code: Vec<u8> = serde_json::from_value(spec["code"][0].clone()).unwrap();
        let plan = compile(&code).unwrap();
        let mut kernel = plan.kernel().unwrap();
        for category in [
            Phase::Offered,
            Phase::Cancelled,
            Phase::Ignored,
            Phase::Open,
            Phase::Disputed,
            Phase::Paid,
            Phase::Refuted,
            Phase::Lapsed,
            Phase::Given,
            Phase::Funding,
        ] {
            for reward in (0..=1024).chain([1_000_000_000, u64::MAX / 5]) {
                let due = if matches!(category, Phase::Given | Phase::Paid) {
                    reward
                } else {
                    0
                };
                let fee = deals::fee(due);
                let calculated = kernel.apply(&[phase(category), reward]).unwrap();
                assert_eq!(calculated, [u64::from(category.is_over()), due - fee, fee])
            }
        }
    }
}
