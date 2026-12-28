use super::*;
use wtn_zyme::book::fused::{
    history::{History, OUTPUT, Projection, WIRE, pick},
    recovery::CAP,
};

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
}

impl Host {
    pub fn read_history(root: &Path, words: &[String], input: impl Read, out: impl Write) -> R<()> {
        Self::history(root, words, input, out, false)
    }
    pub fn read_pick(root: &Path, words: &[String], input: impl Read, out: impl Write) -> R<()> {
        Self::history(root, words, input, out, true)
    }
    fn history(
        root: &Path,
        words: &[String],
        input: impl Read,
        mut out: impl Write,
        selected: bool,
    ) -> R<()> {
        let limit = if selected { pick::WIRE } else { WIRE };
        let [grant, head, ledger, answer, reads, lo, hi] = words else {
            return Err((27, 2));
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
        let mut buf = Vec::new();
        input
            .take(limit as u64 + 1)
            .read_to_end(&mut buf)
            .map_err(|_| (11, 0))?;
        let plan = if selected {
            History::open_pick(&buf, &approved)?
        } else {
            History::open(&buf, &approved)?
        };
        let (required, bounds) = plan.scope();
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
