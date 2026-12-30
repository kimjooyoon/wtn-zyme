use super::*;
use wtn_zyme::book::{effects::forecast::Forecast, fused::events};

pub(super) enum Target<'a> {
    Store(&'a Path),
    Forecast(Forecast),
}

impl Host {
    pub fn forecast(
        before: &str,
        words: &[String],
        mut input: impl Read,
        out: impl Write,
    ) -> R<bool> {
        let [cap, op, args @ ..] = words else {
            return Err((27, 0));
        };
        let trial = Forecast::read(before, cap, op, &mut input)?;
        Self::simulate(trial, args, input, out)
    }

    pub fn record_forecast(
        before: &str,
        words: &[String],
        mut input: impl Read,
        out: impl Write,
    ) -> R<bool> {
        let [op, args @ ..] = words else {
            return Err((27, 0));
        };
        let trial = Forecast::record(before, op, &mut input)?;
        Self::simulate(trial, args, input, out)
    }

    fn simulate(trial: Forecast, args: &[String], input: impl Read, out: impl Write) -> R<bool> {
        let mode = trial.route();
        let target = Target::Forecast(trial);
        match mode {
            events::OP => target.events(args, input, out),
            windows::OP | windows::PROGRAM => {
                target.windows(args, input, out, mode == windows::PROGRAM)
            }
            matrix::OP => target.matrix(args, input, out),
            snapshot::OP => target.snapshot(args, input, out),
            _ => Err((27, 2)),
        }
    }
}

pub(super) fn run<Q>(
    trial: Forecast,
    pin: &Revision,
    seal: &Revision,
    batch: Batch<'_, Q>,
    out: impl Write,
    project: impl FnOnce(&Q, &Ledger, &str) -> R<Vec<u8>>,
) -> R<bool> {
    let after = trial.bind(pin, batch.statements)?;
    let before = trial.before();
    let mut doc = Ledger::new(lines::Text::Memory([before, batch.statements].concat()));
    let mut at = 0;
    for line in before.split_terminator('\n') {
        if lines::split_signature(line).1.is_some() {
            return Err((18, 0));
        }
        doc.add(at, line).map_err(|_| (10, 0))?;
        at += line.len() as u64 + 1;
    }
    doc.settle();
    let (_, decision) = append(&mut doc, at, batch.statements)?;
    doc.settle();
    let view = project(&batch.reads, &doc, &hex::encode(after))?;
    let receipt = judgment::receipt(&doc, batch.count, decision);
    trial.emit(seal, &after, &receipt.to_string(), &view, out)?;
    Ok(true)
}

pub(in crate::native::matched::phase) fn append(
    doc: &mut Ledger,
    mut at: u64,
    statements: &str,
) -> R<(usize, Option<judgment::Decision>)> {
    let parts: Vec<_> = statements.lines().collect();
    check_names(doc, &parts)?;
    let decision = judgment::capture(doc, statements);
    for (i, &part) in parts.iter().enumerate() {
        let err = (26, i + 1);
        if part.len() > Ledger::LONGEST_LINE || lines::split_signature(part).1.is_some() {
            return Err(err);
        }
        if i == 0 || !Ledger::VALIDATES_ON_ADD {
            doc.check(part).map_err(|_| err)?;
        }
        doc.add(at, part).map_err(|_| err)?;
        at += part.len() as u64 + 1;
        if i == 0 {
            doc.prepare_append(parts[1..].iter().copied());
        }
    }
    Ok((parts.len(), decision))
}
