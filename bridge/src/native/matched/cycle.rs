use super::*;
use wtn_zyme::book::cycle::{Cycle, MAX_BYTES};

fn checked<'a>(scope: &Scope, frame: &'a [u8]) -> R<Cycle<'a>> {
    let code = Cycle::parse(frame)?;
    for (i, (actor, _)) in code.queries().take(code.period()).enumerate() {
        scope.permit([0, actor.into(), 0, 0], 0, i)?;
    }
    Ok(code)
}

impl Host {
    pub fn cycle_read(root: &Path, scope: Scope, input: impl Read, out: impl Write) -> R<()> {
        let mut frame = Vec::with_capacity(MAX_BYTES + 1);
        input
            .take(MAX_BYTES as u64 + 1)
            .read_to_end(&mut frame)
            .map_err(|_| (13, 0))?;
        let code = checked(&scope, &frame)?;
        let mut host = Self::open(root, scope)?;
        let (guard, _) = host.lock(false)?;
        if let Ok((doc, _)) = projection::store(&host.file).read_versioned() {
            drop(guard);
            return fold::emit(
                doc,
                &doc.book.holdings(),
                code.queries(),
                code.period(),
                out,
            );
        }
        let (doc, _) = host.store.read_versioned().map_err(|_| (10, 0))?;
        drop(guard);
        native(doc, code.queries(), true, out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn last_actor_and_trailing_bytes_are_checked_before_open() {
        let words = |a: &str, b: &str| [a.to_owned(), b.to_owned()];
        let grant = Scope::read_range(&words("1", "64")).unwrap();
        assert!(!grant.writable());
        assert!(Scope::read_range(&words("2", "1")).is_err());
        assert!(Scope::read_range(&words("0", "65536")).is_err());
        let mut frame = vec![77, 1, 254, 255, 1, 1, 0, 0, 0, 0, 65, 0, 1, 0, 0];
        assert!(matches!(checked(&grant, &frame), Err((18, 1))));
        frame[10] = 64;
        assert_eq!(checked(&grant, &frame).unwrap().queries().len(), 65535);
        frame.push(0);
        assert!(checked(&grant, &frame).is_err());
    }
}
