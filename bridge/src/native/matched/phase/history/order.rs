use super::*;
use wtn_zyme::book::fused::{
    history::sequence::{Sequence, order::Query},
    matrix,
};

impl Host {
    pub fn commit_order(
        root: &Path,
        words: &[String],
        input: impl Read,
        mut out: impl Write,
    ) -> R<bool> {
        let [approval, approved_writes, n, key, end, bytes, limits @ ..] = words else {
            return Err((27, 2));
        };
        let [_, _, _, _, lo, hi, _] = limits else {
            return Err((27, 2));
        };
        let scope = Scope::read_claims(&[lo.clone(), hi.clone()])?;
        let tag = revision(approval)?;
        let writes = revision(approved_writes)?;
        let seq = Sequence::read(n, key, bytes, input)?;
        let order = {
            let text = lines::Text::Memory(String::with_capacity(seq.data().len()));
            let mut reader = Reader(Ledger::new(text), None, Some(seq.data()));
            seq.order(&tag, &writes, end, limits, &mut reader)?
        };
        let mut host = Self::access(root, scope, false)?;
        let mut reply = Vec::new();
        order.execute(|step| {
            reply.clear();
            let tx = events::Submission {
                pin: step.before,
                start: Some(step.start),
                statements: step.statements,
                reads: 0,
            };
            let next = tx
                .write(&mut host, &mut reply, |doc, next| {
                    let lookup = sweep::lookup(doc);
                    match &step.query {
                        Query::Plan(q) => render(q, doc),
                        Query::Snapshot(q) => q.render(doc.day, lookup),
                        Query::Matrix(q) => matrix::project(q, revision(next)?, doc.day, lookup),
                        Query::Windows(q) => q.snapshot(doc.day, lookup),
                    }
                })?
                .ok_or((21, 0))?;
            let next = revision(&next).map_err(|_| (21, 0))?;
            if !step.matches(&next, &reply) || identity(&host.file).ok() != Some(host.identity) {
                return Err((21, 0));
            }
            out.write_all(&reply)
                .and_then(|_| out.flush())
                .map_err(|_| (21, 0))
        })?;
        Ok(true)
    }
}
