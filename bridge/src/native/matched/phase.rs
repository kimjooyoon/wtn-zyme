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
        for (i, id) in plan.bounds().into_iter().enumerate() {
            scope.permit([1, 0, id.into(), 0], 0, i)?;
        }
        let mut host = Self::access(root, scope, false)?;
        let (guard, _) = host.lock(false)?;
        let (doc, version) = host.store.read_versioned().map_err(|_| (10, 0))?;
        if revision(&version)? != plan.revision() {
            return Err((19, 0));
        }
        drop(guard);
        let mut label = doc.phase_labels();
        let mut name = String::with_capacity(6);
        let answer = plan.render(doc.day, |id| {
            use std::fmt::Write as _;
            name.clear();
            write!(&mut name, "c{id}").expect("string");
            label(&name)
        })?;
        output
            .write_all(&answer)
            .and_then(|_| output.flush())
            .map_err(|_| (11, 0))
    }
}
