use super::*;
use wtn_zyme::book::phase::{MAX_FRAME, PhaseBook, Plan};

impl Host {
    pub fn phase_snapshot(
        root: &Path,
        scope: Scope,
        indexed: bool,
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
        let (answer, _) = host.phase_answer(&plan, indexed)?;
        output
            .write_all(&answer)
            .and_then(|_| output.flush())
            .map_err(|_| (11, 0))
    }

    fn phase_answer(&mut self, plan: &Plan<'_>, indexed: bool) -> R<(Vec<u8>, bool)> {
        self.phase_view(
            plan.revision(),
            indexed,
            |book| {
                #[cfg(feature = "sparse-phases")]
                {
                    plan.indexed_ranges(book)
                }
                #[cfg(not(feature = "sparse-phases"))]
                plan.indexed(book)
            },
            |doc| render(plan, doc),
        )
    }

    fn phase_view(
        &mut self,
        expected: Revision,
        indexed: bool,
        fast: impl FnOnce(&PhaseBook) -> R<Vec<u8>>,
        general: impl FnOnce(&Ledger) -> R<Vec<u8>>,
    ) -> R<(Vec<u8>, bool)> {
        let (guard, size) = self.lock(false)?;
        let validate = |version: &str| {
            if revision(version)? != expected
                || identity(&self.file)? != self.identity
                || guard.metadata().map_err(|_| (11, 0))?.len() != size
            {
                return Err((19, 0));
            }
            Ok(())
        };
        if indexed
            && size <= (MAX_EVENTS * 49) as u64
            && let Ok((doc, version)) = projection::phases(&self.file).read_versioned()
        {
            validate(&version)?;
            drop(guard);
            return Ok((fast(&doc.book)?, true));
        }
        let (doc, version) = self.store.read_versioned().map_err(|_| (10, 0))?;
        validate(&version)?;
        drop(guard);
        Ok((general(doc)?, false))
    }
}

#[cfg(not(feature = "sparse-phases"))]
fn render(plan: &Plan<'_>, doc: &Ledger) -> R<Vec<u8>> {
    plan.render(doc.day, labels(doc))
}

#[cfg(not(feature = "sparse-phases"))]
fn labels(doc: &Ledger) -> impl FnMut(u16) -> Option<&'static str> + '_ {
    let mut label = doc.phase_labels();
    let mut name = String::with_capacity(6);
    move |id| {
        use std::fmt::Write as _;
        name.clear();
        write!(&mut name, "c{id}").expect("string");
        label(&name)
    }
}

#[cfg(feature = "sparse-phases")]
fn render(plan: &Plan<'_>, doc: &Ledger) -> R<Vec<u8>> {
    plan.render_snapshot(
        doc.day,
        || {
            doc.phase_totals()
                .into_values()
                .try_fold(0u64, u64::checked_add)
        },
        sweep::lookup(doc),
    )
}
mod events;
mod history;
mod observe;
#[cfg(test)]
mod reduction;
mod sweep;
