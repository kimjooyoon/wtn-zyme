use super::*;
use std::collections::BTreeSet;

pub(super) fn attach(g: &mut Graph) -> R<()> {
    let mut names = BTreeSet::new();
    for f in crate::tranche::FAMILIES {
        let files = [Some(f.src), Some(f.test), f.model];
        for (i, file) in files.iter().enumerate() {
            if let Some(path) = file {
                g.add(f.base + 10 + i as u16, path, Check, "decision contract")?;
            }
        }
        for (i, s) in f.steps.iter().enumerate() {
            if s.id != f.base + i as u16
                || s.name.is_empty()
                || s.name.len() > 16
                || !s
                    .name
                    .bytes()
                    .all(|c| c.is_ascii_lowercase() || c == b'_' || c.is_ascii_digit())
                || !names.insert(s.name)
                || s.fields.len() > 10
            {
                return Err((27, s.id as usize));
            }
            g.add(s.id, s.key, Wire(63), s.tags)?;
            g.link("task_graph", Offers, s.key)?;
            for rule in ["host_authority", "pure_runtime", "bounded_context"] {
                g.link(s.key, Requires, rule)?;
            }
            g.link(s.key, Excludes, "implicit_write")?;
            if let Some(prev) = s.after {
                let prior = f.steps.iter().find(|p| p.id == prev).ok_or((31, 0))?;
                g.link(s.key, Requires, prior.key)?;
            }
            for path in files.into_iter().flatten() {
                g.link(s.key, CheckedBy, path)?;
            }
        }
    }
    Ok(())
}
