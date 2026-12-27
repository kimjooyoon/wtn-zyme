use super::*;
use wtn_zyme::book::scatter::{KEYS, Map, PREFIX, extent};
mod commit;

const MAX_CACHE: usize = 65536;

#[derive(Default)]
struct Cache {
    payload: Vec<u8>,
    ends: Vec<u32>,
    full: bool,
}

impl Write for Cache {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        if bytes.len() > MAX_CACHE - self.payload.len() {
            self.full = true;
            return Err(std::io::ErrorKind::FileTooLarge.into());
        }
        if self.ends.len() >= KEYS
            || !bytes.ends_with(b"\n")
            || bytes[..bytes.len() - 1].contains(&b'\n')
        {
            return Err(std::io::ErrorKind::InvalidData.into());
        }
        let n = self.payload.len() + bytes.len();
        if n > self.payload.capacity() {
            self.payload
                .reserve_exact(n.next_power_of_two() - self.payload.len());
        }
        self.payload.extend_from_slice(bytes);
        self.ends.push(n as u32);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

impl Cache {
    fn emit(&self, map: &Map<'_>, mut out: impl Write) -> R<()> {
        if self.ends.len() != map.keys().len() {
            return Err((31, 0));
        }
        for (i, &slot) in map.slots().iter().enumerate() {
            let k = usize::from(slot);
            let start = if k == 0 { 0 } else { self.ends[k - 1] as usize };
            let end = self.ends[k] as usize;
            out.write_all(&self.payload[start..end])
                .map_err(|_| (11, i))?;
        }
        out.flush().map_err(|_| (11, map.slots().len()))
    }
}

enum Source<'a> {
    Native(&'a Ledger),
    Projected(&'a projection::Projection, Held<'a>),
}

impl<'a> Source<'a> {
    fn projected(doc: &'a projection::Projection) -> Self {
        Self::Projected(doc, doc.book.holdings())
    }

    fn exceeds(&self, map: &Map<'_>) -> bool {
        let Self::Projected(_, view) = self else {
            return false;
        };
        let per_claim =
            ITEM_START.len() + ITEM_PAYER.len() + ITEM_REWARD.len() + ITEM_END.len() + 3;
        if map.keys().len() * wtn_zyme::book::held::PAGE * per_claim <= MAX_CACHE {
            return false;
        }
        let mut bytes = 0;
        for (actor, cursor) in map.keys() {
            bytes += per_claim * view.page(actor, cursor.unwrap_or(0)).0.len();
            if bytes > MAX_CACHE {
                return true;
            }
        }
        false
    }
    fn stream(&self, map: &Map<'_>, out: impl Write) -> R<()> {
        match self {
            Self::Projected(doc, view) => fold::emit_pages(doc, view, map.queries(), out),
            Self::Native(_) => self.render(map.queries(), true, out),
        }
    }
    fn render(
        &self,
        ids: impl ExactSizeIterator<Item = Query>,
        cache: bool,
        out: impl Write,
    ) -> R<()> {
        match self {
            Self::Native(doc) => native(doc, ids, cache, out),
            Self::Projected(doc, view) => send(ids, cache, out, |query, row| {
                fold::render(doc, view, query, row)
            }),
        }
    }

    fn emit(&self, map: &Map<'_>, out: impl Write) -> R<()> {
        if map.keys().len() == map.slots().len() {
            return self.render(map.queries(), false, out);
        }
        if self.exceeds(map) {
            return self.stream(map, out);
        }
        let n = map.keys().len();
        let mut cache = Cache {
            payload: Vec::with_capacity(n * 80),
            ends: Vec::with_capacity(n),
            full: false,
        };
        let result = self.render(map.keys(), false, &mut cache);
        if cache.full {
            drop(cache);
            return self.stream(map, out);
        }
        result.map_err(|(code, at)| {
            let i = map
                .slots()
                .iter()
                .position(|&n| usize::from(n) == at)
                .unwrap_or(map.slots().len());
            (code, i)
        })?;
        cache.emit(map, out)
    }
}

fn checked<'a>(scope: &Scope, tag: &Revision, bytes: &'a [u8]) -> R<Map<'a>> {
    let map = Map::open(bytes, tag)?;
    permit(scope, &map)?;
    Ok(map)
}

fn permit(scope: &Scope, map: &Map<'_>) -> R<()> {
    for (index, (actor, _)) in map.keys().enumerate() {
        if let Err((code, _)) = scope.permit([0, actor.into(), 0, 0], 0, index) {
            let i = map
                .slots()
                .iter()
                .position(|&s| usize::from(s) == index)
                .ok_or((31, 0))?;
            return Err((code, i));
        }
    }
    Ok(())
}

fn receive(input: impl Read) -> R<Vec<u8>> {
    packet_bytes::<PREFIX>(input, |p| Ok(extent(p)))
}

fn packet_bytes<const N: usize>(
    mut input: impl Read,
    size: impl FnOnce([u8; N]) -> R<usize>,
) -> R<Vec<u8>> {
    let mut prefix = [0; N];
    input.read_exact(&mut prefix).map_err(|e| match e.kind() {
        std::io::ErrorKind::UnexpectedEof => (4, 0),
        _ => (13, 0),
    })?;
    let size = size(prefix)?;
    let mut bytes = Vec::with_capacity(size + 1);
    bytes.extend_from_slice(&prefix);
    input
        .take((size - N + 1) as u64)
        .read_to_end(&mut bytes)
        .map_err(|_| (13, 0))?;
    Ok(bytes)
}

impl Host {
    pub fn scatter(
        root: &Path,
        scope: Scope,
        tag: Revision,
        input: impl Read,
        out: impl Write,
    ) -> R<()> {
        let bytes = receive(input)?;
        let map = checked(&scope, &tag, &bytes)?;
        let mut host = Self::access(root, scope, false)?;
        let (guard, _) = host.lock(false)?;
        let mut projected = projection::store(&host.file);
        let release = |rev: &str| -> R<()> {
            if &revision(rev)? != map.revision() {
                return Err((19, 0));
            }
            drop(guard);
            Ok(())
        };
        let source = if let Ok((doc, rev)) = projected.read_versioned() {
            release(&rev)?;
            Source::projected(doc)
        } else {
            let (doc, rev) = host.store.read_versioned().map_err(|_| (10, 0))?;
            release(&rev)?;
            Source::Native(doc)
        };
        source.emit(&map, out)
    }
}

#[cfg(test)]
mod tests;
