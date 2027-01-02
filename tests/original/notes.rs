type Slot = [u8; 32];

#[derive(Clone, Copy, Eq, PartialEq)]
enum Note {
    Fix,
    Retest,
    Dispute,
    Resolution,
}

struct Record {
    original: Frozen,
    links: Arc<Links>,
}

type Links = BTreeMap<u64, (u64, Note, u64)>;

struct Checkpoint {
    fix: u64,
    review: u64,
    covered: std::sync::Weak<Links>,
}

impl Record {
    fn note(&mut self, source: &review::Current, slot: Slot, id: u64, parent: u64, kind: Note) -> Option<bool> {
        let (_, seen, _) = self.original.view.observe(source)?;
        if kind == Note::Resolution
            || slot != self.original.slot
            || id == 0
            || (parent != 0 && !self.links.contains_key(&parent))
        {
            return None;
        }
        if let Some(&(prior, old, _)) = self.links.get(&id) {
            return ((prior, old) == (parent, kind)).then_some(false);
        }
        if self.links.len() >= MAX_SLOTS
            || (kind == Note::Dispute && parent != 0 && self.links.get(&parent)?.1 != Note::Fix)
        {
            return None;
        }
        Arc::make_mut(&mut self.links).insert(id, (parent, kind, seen));
        Some(true)
    }

    fn resolved(&self, objection: u64) -> bool {
        self.links.values().any(|&(parent, kind, _)| parent == objection && kind == Note::Resolution)
    }

    fn resolve(
        &mut self,
        source: &review::Current,
        authority: &review::Handle,
        id: u64,
        fix: u64,
        objection: u64,
    ) -> Option<bool> {
        let approval = source.read(self.original.slot, authority)?;
        let now = approval.view();
        let (_, seen) = now.binding();
        let &(parent, kind, opened) = self.links.get(&objection)?;
        if !self.original.view.same_book(&now)
            || id == 0
            || parent != fix
            || kind != Note::Dispute
            || self.links.get(&fix)?.1 != Note::Fix
            || seen <= opened
        {
            return None;
        }
        let event = (objection, Note::Resolution, seen);
        if let Some(old) = self.links.get(&id) {
            return (*old == event).then_some(false);
        }
        if self.links.len() >= MAX_SLOTS || self.resolved(objection) {
            return None;
        }
        Arc::make_mut(&mut self.links).insert(id, event);
        Some(true)
    }

    fn checkpoint(&self, source: &review::Current, fix: u64) -> Option<Checkpoint> {
        let (_, review, _) = self.original.view.observe(source)?;
        (self.links.get(&fix)?.1 == Note::Fix).then(|| Checkpoint { fix, review, covered: Arc::downgrade(&self.links) })
    }

    fn projection(
        &self,
        source: &review::Current,
        checkpoint: Option<&Checkpoint>,
    ) -> Option<(u64, u64, usize, &'static str)> {
        let mark = checkpoint?;
        let history = mark.covered.upgrade()?;
        let (_, seen, _) = self.original.view.observe(source)?;
        if seen != mark.review || !Arc::ptr_eq(&self.links, &history) || history.get(&mark.fix)?.1 != Note::Fix {
            return None;
        }
        let mut state = "none";
        for (&id, &(fix, kind, _)) in history.iter() {
            if fix == mark.fix && kind == Note::Dispute {
                if !self.resolved(id) {
                    state = "open";
                    break;
                }
                state = "resolved";
            }
        }
        Some((mark.fix, seen, history.len(), state))
    }
}
