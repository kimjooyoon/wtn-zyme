use super::*;
use wtn_zyme::book::cycle::{Cycle, MAX_BYTES};
use wtn_zyme::book::period;

fn checked<'a>(scope: &Scope, frame: &'a [u8]) -> R<Cycle<'a>> {
    let code = Cycle::parse(frame)?;
    for (i, (actor, _)) in code.queries().take(code.period()).enumerate() {
        scope.permit([0, actor.into(), 0, 0], 0, i)?;
    }
    Ok(code)
}

#[derive(Default)]
struct Rows(Vec<u8>);

impl Write for Rows {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        if bytes.len() > period::MAX_FRAME - 5 - self.0.len() {
            return Err(std::io::ErrorKind::FileTooLarge.into());
        }
        self.0.extend_from_slice(bytes);
        Ok(bytes.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

pub(super) fn packet(
    doc: &projection::Projection,
    ids: impl ExactSizeIterator<Item = Query>,
    width: usize,
) -> R<Vec<u8>> {
    let mut rows = Rows::default();
    let count = ids.len();
    fold::direct(doc, &doc.book.holdings(), ids.take(width), &mut rows)?;
    period::pack(count, width, &rows.0)
}

impl Host {
    pub fn expand_cycle(words: &[String], input: impl Read, mut out: impl Write) -> R<()> {
        let arg = |s: &str| {
            if s.len() > 7
                || (s.len() > 1 && s.starts_with('0'))
                || !s.bytes().all(|b| b.is_ascii_digit())
            {
                return Err((27, 0));
            }
            s.parse::<usize>().map_err(|_| (27, 0))
        };
        let (start, count, limit) = match words {
            [mode, start, count, limit] if mode == "99" => {
                (arg(start)?, Some(arg(count)?), arg(limit)?)
            }
            [mode, start, limit] if mode == "100" => (arg(start)?, None, arg(limit)?),
            _ => return Err((27, 0)),
        };
        let mut frame = Vec::new();
        input
            .take(period::MAX_FRAME as u64 + 1)
            .read_to_end(&mut frame)
            .map_err(|_| (13, 0))?;
        match count {
            Some(take) => period::expand(&frame, start, take, limit, &mut out)?,
            None => period::prefix(&frame, start, limit, &mut out)?,
        }
        out.flush().map_err(|_| (11, start + count.unwrap_or(0)))
    }

    pub fn cycle_read(
        root: &Path,
        scope: Scope,
        packed: bool,
        input: impl Read,
        mut out: impl Write,
    ) -> R<()> {
        let mut frame = Vec::with_capacity(MAX_BYTES + 1);
        input
            .take(MAX_BYTES as u64 + 1)
            .read_to_end(&mut frame)
            .map_err(|_| (13, 0))?;
        let code = checked(&scope, &frame)?;
        let count = code.queries().len();
        let p = code.period();
        if packed && !period::selects(count, p) {
            return Err((4, p));
        }
        let mut host = Self::open(root, scope)?;
        let (guard, _) = host.lock(false)?;
        let packet = if let Ok((doc, _)) = projection::store(&host.file).read_versioned() {
            drop(guard);
            if !packed {
                return fold::emit(doc, &doc.book.holdings(), code.queries(), p, out);
            }
            packet(doc, code.queries(), p)?
        } else {
            let (doc, _) = host.store.read_versioned().map_err(|_| (10, 0))?;
            drop(guard);
            if !packed {
                return native(doc, code.queries(), true, out);
            }
            let mut rows = Rows::default();
            native(doc, code.queries().take(p), true, &mut rows)?;
            period::pack(count, p, &rows.0)?
        };
        out.write_all(&packet)
            .and_then(|_| out.flush())
            .map_err(|_| (11, 0))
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
