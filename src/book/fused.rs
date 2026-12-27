use super::{Event, MAX_EVENTS, R, Value, held, json, post, scatter, series::Word};

pub const MODE: u8 = 104;
pub const PREFIX: usize = 4 + scatter::PREFIX;
pub const MAX_BYTES: usize = 4 + scatter::MAX_BYTES + 8 * MAX_EVENTS;

fn parts(p: [u8; PREFIX]) -> R<(usize, usize)> {
    let [MODE, 1, lo, hi, rest @ ..] = p else {
        return Err((9, 0));
    };
    let count = usize::from(u16::from_le_bytes([lo, hi])) + 1;
    Ok((4 + scatter::extent(rest), count))
}

pub fn extent(p: [u8; PREFIX]) -> R<usize> {
    parts(p).map(|(cut, n)| cut + n * 8)
}

pub struct Commit<'a> {
    map: scatter::Map<'a>,
    words: &'a [[u8; 8]],
}

impl<'a> Commit<'a> {
    pub fn open(bytes: &'a [u8], pin: &[u8; 32], tag: &[u8; 32]) -> R<Self> {
        let prefix = *bytes.first_chunk::<PREFIX>().ok_or((4, 0))?;
        let (cut, n) = parts(prefix)?;
        if bytes.len() != cut + 8 * n {
            return Err((25, 0));
        }
        if &post::seal(MODE, pin, bytes) != tag {
            return Err((31, 0));
        }
        let map = directory(&bytes[4..cut], pin)?;
        let (words, _) = bytes[cut..].as_chunks::<8>();
        Ok(Self { map, words })
    }

    pub fn reads(&self) -> &scatter::Map<'a> {
        &self.map
    }

    pub fn writes(&self) -> impl ExactSizeIterator<Item = R<Event>> + '_ {
        self.words
            .iter()
            .enumerate()
            .map(|(i, word)| Word::unpack(*word).ok_or((27, i)))
    }
}

fn directory<'a>(bytes: &'a [u8], pin: &[u8; 32]) -> R<scatter::Map<'a>> {
    let map = scatter::Map::parse(bytes)?;
    if map.revision() != pin {
        return Err((19, 0));
    }
    Ok(map)
}

pub struct Pending<'a, T> {
    src: T,
    pin: &'a [u8; 32],
    tag: &'a [u8; 32],
    header: &'a [u8],
    digest: post::Binding,
    left: usize,
    total: usize,
    block: [u8; 8192],
    at: usize,
    end: usize,
    error: Option<crate::Fault>,
}

fn exact(src: &mut impl std::io::Read, bytes: &mut [u8], short: u32) -> R<()> {
    src.read_exact(bytes).map_err(|e| {
        if e.kind() == std::io::ErrorKind::UnexpectedEof {
            (short, 0)
        } else {
            (13, 0)
        }
    })
}

impl<'a, T: std::io::Read> Pending<'a, T> {
    pub fn start(
        mut src: T,
        buf: &'a mut Vec<u8>,
        pin: &'a [u8; 32],
        tag: &'a [u8; 32],
    ) -> R<Self> {
        let mut p = [0; PREFIX];
        exact(&mut src, &mut p, 4)?;
        let (cut, n) = parts(p)?;
        buf.resize(cut, 0);
        buf[..PREFIX].copy_from_slice(&p);
        exact(&mut src, &mut buf[PREFIX..], 25)?;
        let digest = post::Binding::new(MODE, pin, buf);
        Ok(Self {
            src,
            header: &buf[4..],
            pin,
            tag,
            left: n,
            total: n,
            digest,
            block: [0; 8192],
            at: 0,
            end: 0,
            error: None,
        })
    }

    pub fn count_words(&self) -> usize {
        self.total
    }

    fn refill(&mut self) -> R<()> {
        let n = (self.left * 8).min(self.block.len());
        exact(&mut self.src, &mut self.block[..n], 25)?;
        self.digest.extend(&self.block[..n]);
        self.at = 0;
        self.end = n;
        self.left -= n / 8;
        Ok(())
    }

    pub fn verify_directory(mut self) -> R<scatter::Map<'a>> {
        if let Some(fault) = self.error {
            return Err(fault);
        }
        while self.left > 0 {
            self.refill()?;
        }
        let mut extra = [0; 1];
        loop {
            match self.src.read(&mut extra) {
                Ok(0) => break,
                Ok(_) => return Err((25, 0)),
                Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
                Err(_) => return Err((13, 0)),
            }
        }
        if &self.digest.finish() != self.tag {
            return Err((31, 0));
        }
        directory(self.header, self.pin)
    }
}

impl<T: std::io::Read> Iterator for Pending<'_, T> {
    type Item = R<Event>;
    fn next(&mut self) -> Option<Self::Item> {
        if self.error.is_some() {
            return None;
        }
        if self.at == self.end {
            if self.left == 0 {
                return None;
            }
            if let Err(fault) = self.refill() {
                self.error = Some(fault);
                return Some(Err(fault));
            }
        }
        let i = self.total - self.left - (self.end - self.at) / 8;
        let p = self.at;
        self.at += 8;
        Some(Word::unpack(*self.block[p..].first_chunk::<8>()?).ok_or((27, i)))
    }
}

pub struct Prepared {
    bytes: Vec<u8>,
    tag: [u8; 32],
    pin: [u8; 32],
    counts: [u64; 4],
}

impl Prepared {
    pub fn header(&self) -> Value {
        self.view(0)
    }

    pub fn release(self, expected: &[u8; 32], max: usize) -> R<Vec<u8>> {
        if expected != &self.tag {
            return Err((31, 0));
        }
        if max < self.bytes.len() {
            return Err((4, self.bytes.len()));
        }
        Ok(self.bytes)
    }

    pub(super) fn view(&self, limit: u64) -> Value {
        let [writes, debit, reads, keys] = self.counts;
        let n = self.bytes.len();
        let wire = (n as u64 * 2 <= limit).then(|| hex::encode(&self.bytes));
        json!([
            64,
            [MODE, 3, hex::encode(self.pin), hex::encode(self.tag)],
            [writes, debit, reads, keys, n],
            wire,
            false
        ])
    }
}

pub(crate) fn prepare(args: &[Value], bank: &crate::library::Bank) -> R<Prepared> {
    match args {
        [mode, rev, rows, queries] if mode == 104 => compile(rev, rows, queries, None),
        [mode, rev, job, rows, queries] if mode == 104 => {
            let product = bank.product(job)?;
            compile(rev, rows, queries, Some(&product.plan))
        }
        _ => Err((27, 1)),
    }
}

fn compile(rev: &Value, rows: &Value, queries: &Value, plan: Option<&crate::Plan>) -> R<Prepared> {
    let pin = post::revision(rev)?;
    let rows = rows
        .as_array()
        .filter(|s| (1..=MAX_EVENTS).contains(&s.len()))
        .ok_or((4, 3))?;
    let asks = queries.as_array().ok_or((27, 4))?;
    let map = scatter::encode(
        &pin,
        asks.iter().enumerate().map(|(i, v)| held::query(v, i)),
    )?;
    let keys = usize::from(map[4]) + 1;
    let mut frame = Vec::with_capacity(4 + map.len() + 8 * rows.len());
    frame.extend([MODE, 1, 0, 0]);
    frame.extend_from_slice(&map);
    drop(map);
    let mut n = 0usize;
    let mut debit = 0u64;
    held::for_writes(rows, plan, |i, event| {
        if n == MAX_EVENTS {
            return Err((4, i));
        }
        frame.extend(Word::pack(event).ok_or((27, i))?);
        n += 1;
        debit += event[3];
        Ok(())
    })?;
    let last = n.checked_sub(1).ok_or((4, 3))? as u16;
    frame[2..4].copy_from_slice(&last.to_le_bytes());
    let tag = post::seal(MODE, &pin, &frame);
    Ok(Prepared {
        bytes: frame,
        tag,
        pin,
        counts: [n as u64, debit, asks.len() as u64, keys as u64],
    })
}
