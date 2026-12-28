use super::*;
use wtn_zyme::book::phase::{MAX_FRAME, Plan};

impl Host {
    pub fn phase_snapshot(
        root: &Path,
        scope: Scope,
        tag: Revision,
        input: impl Read,
        mut output: impl Write,
    ) -> R<()> {
        let mut frame = Vec::new();
        input
            .take(MAX_FRAME as u64 + 1)
            .read_to_end(&mut frame)
            .map_err(|_| (11, 0))?;
        let plan = Plan::open(&frame, &tag)?;
        scope.permit_phases(plan.bounds())?;
        let mut host = Self::access(root, scope, false)?;
        let (guard, _) = host.lock(false)?;
        let (doc, version) = host.store.read_versioned().map_err(|_| (10, 0))?;
        if revision(&version)? != plan.revision() {
            return Err((19, 0));
        }
        drop(guard);
        let answer = render(&plan, doc)?;
        output
            .write_all(&answer)
            .and_then(|_| output.flush())
            .map_err(|_| (11, 0))
    }
}

fn render(plan: &Plan<'_>, doc: &Ledger) -> R<Vec<u8>> {
    let mut label = doc.phase_labels();
    let mut name = String::with_capacity(6);
    plan.render(doc.day, |id| {
        use std::fmt::Write as _;
        name.clear();
        write!(&mut name, "c{id}").expect("string");
        label(&name)
    })
}
mod events;
mod history;
mod observe;
