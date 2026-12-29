use super::*;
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
}

struct Reader(Ledger);
impl Projection for Reader {
    fn apply(&mut self, at: u64, raw: &str) -> R<()> {
        let (statement, sig) = lines::split_signature(raw);
        if sig.is_some() || statement.split_whitespace().next() == Some("key") {
            return Err((18, 0));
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
            .filter(|n| (1..=7).contains(n))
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
        let mut doc = Reader(Ledger::new(lines::Text::File(copy)));
        let bytes = plan.collect(BufReader::new(&guard), size, &head, cap, &mut doc)?;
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
