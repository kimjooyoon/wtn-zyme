use super::*;

struct Snapshot {
    grant: Grant,
    reads: usize,
    reply: usize,
}

impl Snapshot {
    fn parse(words: &[String]) -> R<Self> {
        let [base @ .., reads, reply] = words else {
            return Err((27, 2));
        };
        let reads = number(reads, MAX_READS as u64)? as usize;
        let reply = number(reply, windows::MAX_VIEW as u64)? as usize;
        Ok(Self {
            grant: Grant::parse(base)?,
            reads,
            reply,
        })
    }

    fn cap(&self) -> usize {
        snapshot::MAX_FRAME - MAX_BYTES + self.grant.bytes
    }

    fn apply(
        self,
        target: Target<'_>,
        frame: &[u8],
        start: Option<u64>,
        out: impl Write,
    ) -> R<bool> {
        if frame.len() > self.cap() {
            return Err((4, 0));
        }
        let grant = self.grant;
        let batch = snapshot::Commit::open_snapshot(frame, &grant.pin, &grant.seal, &grant.digest)?;
        let view = &batch.reads;
        if view.reads() > self.reads || view.view_bound() > self.reply {
            return Err((18, 0));
        }
        let bounds = view.bounds();
        grant.submit(target, batch, bounds, start, out, |plan, doc, _| {
            plan.render(doc.day, sweep::lookup(doc))
        })
    }
}

impl Target<'_> {
    pub(super) fn snapshot(self, words: &[String], input: impl Read, out: impl Write) -> R<bool> {
        let spec = Snapshot::parse(words)?;
        let mut frame = Vec::new();
        input
            .take(spec.cap() as u64 + 1)
            .read_to_end(&mut frame)
            .map_err(|_| (11, 0))?;
        spec.apply(self, &frame, None, out)
    }
}

impl Host {
    pub fn commit_snapshot(
        root: &Path,
        words: &[String],
        input: impl Read,
        out: impl Write,
    ) -> R<bool> {
        Target::Store(root).snapshot(words, input, out)
    }

    pub fn commit_session(
        root: &Path,
        words: &[String],
        input: impl BufRead,
        mut out: impl Write,
    ) -> R<bool> {
        let [base @ .., key] = words else {
            return Err((27, 2));
        };
        let spec = Snapshot::parse(base)?;
        let key = revision(key)?;
        let (frame, start) = snapshot::stage::approved(input, &mut out, &key)?;
        spec.apply(Target::Store(root), &frame, Some(start), out)
    }
}
