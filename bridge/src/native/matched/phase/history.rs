use super::*;
mod order;
use crate::judgment;
use wtn_zyme::book::fused::history::reconcile::{Journal, Records, page::Page};
use wtn_zyme::book::fused::{
    history::{History, OUTPUT, Projection, WIRE, join, pick},
    recovery::CAP,
    windows::View,
};
use wtn_zyme::book::phase::sweep::MAX_READS;

enum Mode {
    All,
    Pick,
    Join(usize),
    Reconcile(Records),
    Replies(Page),
}

struct Window {
    end: u64,
    count: usize,
    decision: Option<judgment::Decision>,
}

struct Reader<'a>(Ledger, Option<Window>, Option<&'a str>);

impl Reader<'_> {
    fn predict(&mut self, at: u64, raw: &str, log: &str) -> R<()> {
        let lines::Text::Memory(text) = self.0.text() else {
            return Err((18, 0));
        };
        if let Some(w) = &mut self.1 {
            if w.count == 0 {
                let statements = log.get(at as usize..w.end as usize).ok_or((25, 0))?;
                text.push_str(statements);
                (w.count, w.decision) = events::append(&mut self.0, at, statements)?;
            }
        } else {
            text.push_str(raw);
            let line = raw.strip_suffix('\n').ok_or((10, 0))?;
            if lines::split_signature(line).1.is_some() {
                return Err((18, 0));
            }
            self.0.add(at, line).map_err(|_| (10, 0))?;
        }
        Ok(())
    }
}

impl Journal for Reader<'_> {
    fn begin(&mut self, end: u64) {
        self.0.settle();
        self.1 = Some(Window {
            end,
            count: 0,
            decision: None,
        });
    }

    fn receipt(&mut self) -> R<serde_json::Value> {
        let window = self.1.take().filter(|w| w.count > 0).ok_or((25, 0))?;
        Ok(judgment::receipt(&self.0, window.count, window.decision))
    }
}

impl Projection for Reader<'_> {
    fn apply(&mut self, at: u64, raw: &str) -> R<()> {
        if let Some(log) = self.2 {
            return self.predict(at, raw, log);
        }
        let (statement, sig) = lines::split_signature(raw);
        if sig.is_some() || statement.split_whitespace().next() == Some("key") {
            return Err((18, 0));
        }
        if let Some(w) = &mut self.1 {
            if w.count == 0 && at + raw.len() as u64 == w.end {
                w.decision = judgment::capture(&self.0, statement);
            }
            w.count += 1;
        }
        self.0.add(at, statement).map_err(|_| (10, 0))
    }
    fn skip(&mut self, _: &Plan<'_>) -> R<()> {
        self.0.settle();
        Ok(())
    }
    fn project(&mut self, query: &Plan<'_>) -> R<Vec<u8>> {
        self.0.settle();
        render(query, &self.0)
    }
    fn snapshot(
        &mut self,
        view: &wtn_zyme::book::fused::snapshot::View<'_>,
        keep: bool,
    ) -> R<Vec<u8>> {
        self.0.settle();
        if keep {
            view.render(self.0.day, sweep::lookup(&self.0))
        } else {
            Ok(Vec::new())
        }
    }
    fn matrix(
        &mut self,
        view: &wtn_zyme::book::phase::matrix::Matrix<'_>,
        keep: bool,
    ) -> R<Vec<u8>> {
        self.0.settle();
        if keep {
            wtn_zyme::book::fused::matrix::project(
                view,
                view.revision(),
                self.0.day,
                sweep::lookup(&self.0),
            )
        } else {
            Ok(Vec::new())
        }
    }
    fn windows(&mut self, view: &View<'_>, keep: bool) -> R<Vec<u8>> {
        self.0.settle();
        if keep {
            view.snapshot(self.0.day, sweep::lookup(&self.0))
        } else {
            Ok(Vec::new())
        }
    }
}

impl Host {
    pub fn forecast_chain(
        count: &str,
        words: &[String],
        input: impl Read,
        mut out: impl Write,
    ) -> R<bool> {
        let [grant, end, bytes, limits @ ..] = words else {
            return Err((27, 2));
        };
        let seq =
            wtn_zyme::book::fused::history::sequence::Sequence::read(count, grant, bytes, input)?;
        let text = lines::Text::Memory(String::with_capacity(seq.data().len()));
        let mut reader = Reader(Ledger::new(text), None, Some(seq.data()));
        let issued = seq.forecast(end, limits, &mut reader)?;
        out.write_all(&issued)
            .and_then(|_| out.flush())
            .map_err(|_| (11, 0))?;
        Ok(true)
    }

    pub fn reconcile(
        root: &Path,
        words: &[String],
        mut input: impl Read,
        out: impl Write,
    ) -> R<()> {
        let [n, pin, base @ ..] = words else {
            return Err((27, 2));
        };
        let records = Records::read(join::count(n)?, &revision(pin)?, &mut input)?;
        Self::history(root, base, input, out, Mode::Reconcile(records))
    }

    pub fn replies(root: &Path, words: &[String], mut input: impl Read, out: impl Write) -> R<()> {
        let [n, pin, token, from, limit, base @ ..] = words else {
            return Err((27, 2));
        };
        let records = Records::read(join::count(n)?, &revision(pin)?, &mut input)?;
        let page = Page::new(records, revision(token)?, from, limit)?;
        Self::history(root, base, input, out, Mode::Replies(page))
    }

    pub fn read_history(root: &Path, words: &[String], input: impl Read, out: impl Write) -> R<()> {
        Self::history(root, words, input, out, Mode::All)
    }
    pub fn read_pick(root: &Path, words: &[String], input: impl Read, out: impl Write) -> R<()> {
        Self::history(root, words, input, out, Mode::Pick)
    }
    pub fn read_join(root: &Path, words: &[String], input: impl Read, out: impl Write) -> R<()> {
        let [n, base @ ..] = words else {
            return Err((27, 2));
        };
        Self::history(root, base, input, out, Mode::Join(join::count(n)?))
    }
    fn history(
        root: &Path,
        words: &[String],
        input: impl Read,
        mut out: impl Write,
        mode: Mode,
    ) -> R<()> {
        let selected = matches!(mode, Mode::Pick);
        let limit = if selected { pick::WIRE } else { WIRE };
        let [grant, head, ledger, answer, reads, lo, hi, extra @ ..] = words else {
            return Err((27, 2));
        };
        let positions = match extra {
            [] => None,
            [s] => Some(
                s.parse::<usize>()
                    .ok()
                    .filter(|v| (1..=MAX_READS).contains(v) && v.to_string() == *s)
                    .ok_or((18, 0))?,
            ),
            _ => return Err((27, 2)),
        };
        let approved = revision(grant)?;
        let head = revision(head)?;
        let size = ledger
            .parse::<u64>()
            .ok()
            .filter(|n| (1..=CAP).contains(n))
            .ok_or((18, 0))?;
        let cap = answer
            .parse::<usize>()
            .ok()
            .filter(|n| (1..=OUTPUT).contains(n))
            .ok_or((18, 0))?;
        let reads = reads
            .parse::<u8>()
            .ok()
            .filter(|n| {
                if matches!(mode, Mode::Replies(_)) {
                    (25..=31).contains(n)
                } else if matches!(mode, Mode::Reconcile(_)) {
                    (9..=15).contains(n)
                } else {
                    (1..=7).contains(n)
                }
            })
            .ok_or((18, 0))?;
        let scope = Scope::read_claims(&[lo.clone(), hi.clone()])?;
        let buf = if let Mode::Join(n) = mode {
            join::Program::read(n, BufReader::new(input))?.release(&approved, limit)?
        } else {
            let mut buf = Vec::new();
            input
                .take(limit as u64 + 1)
                .read_to_end(&mut buf)
                .map_err(|_| (11, 0))?;
            buf
        };
        let plan = if selected {
            History::open_pick(&buf, &approved)?
        } else {
            History::open(&buf, &approved)?
        };
        let (required, bounds) = plan.scope();
        match (plan.window_positions(), positions) {
            (None, None) => (),
            (Some(n), Some(cap)) if n <= cap => (),
            _ => return Err((18, 0)),
        }
        if required & !reads != 0 {
            return Err((18, 0));
        }
        scope.permit_phases(bounds)?;
        let host = Self::access(root, scope, false)?;
        let (guard, len) = host.guard(false, size)?;
        if len != size {
            return Err((19, 0));
        }
        let copy = guard.try_clone().map_err(|_| (11, 0))?;
        let mut doc = Reader(Ledger::new(lines::Text::File(copy)), None, None);
        let ledger = BufReader::new(&guard);
        let bytes = if let Mode::Replies(page) = mode {
            plan.replies(ledger, size, &head, cap, &mut doc, &page)?
        } else if let Mode::Reconcile(records) = mode {
            plan.reconcile(ledger, size, &head, cap, &mut doc, &records)?
        } else {
            plan.collect(ledger, size, &head, cap, &mut doc)?
        };
        drop(doc);
        if identity(&host.file)? != host.identity
            || guard.metadata().map_err(|_| (11, 0))?.len() != size
        {
            return Err((19, 0));
        }
        drop(guard);
        out.write_all(&bytes)
            .and_then(|_| out.flush())
            .map_err(|_| (11, 0))
    }
}
