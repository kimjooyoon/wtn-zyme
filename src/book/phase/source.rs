use super::{HEAD, LIMIT, PhaseBook, Plan, QUERIES, R, Value, json, pack, post, render};
use sha2::{Digest, Sha256};
use std::io::Read;
mod stream;
pub(in crate::book) use stream::directory;
#[cfg(test)]
mod tests;

pub const OP: u8 = 140;
pub const LITERAL: u8 = 141;
pub const MAX_FRAME: usize = HEAD + LIMIT * 2;
pub const MAX_INPUT: usize =
    QUERIES[0].len() + QUERIES[1].len() + QUERIES[2].len() + 3 * (1 + 7 * LIMIT);

fn advance(mask: u8, name: &[u8], i: usize) -> R<u8> {
    let mode = QUERIES
        .iter()
        .position(|q| q.as_bytes() == name)
        .ok_or((27, i))?;
    let flag = 1 << mode;
    if mask >= flag {
        return Err((27, i));
    }
    Ok(mask | flag)
}

fn mode(input: &mut impl std::io::BufRead, mask: u8, i: usize) -> R<u8> {
    let mut word = [0; 13];
    for n in 0..word.len() {
        input.read_exact(&mut word[n..=n]).map_err(|_| (27, i))?;
        if word[n] == b' ' {
            return advance(mask, &word[..n], i);
        }
    }
    Err((27, i))
}

fn commands(mut raw: &[u8]) -> R<(u8, &[u8])> {
    if raw.last() != Some(&b'\n') {
        return Err((27, 0));
    }
    let mut mask = 0u8;
    let mut common: Option<&[u8]> = None;
    while !raw.is_empty() {
        let i = mask.count_ones() as usize;
        mask = mode(&mut raw, mask, i)?;
        if let Some(row) = common {
            raw = raw.strip_prefix(row).ok_or((27, i))?;
        } else {
            let start = raw;
            let n = std::io::BufRead::skip_until(&mut raw, 10).map_err(|_| (11, i))?;
            common = Some(&start[..n]);
        }
    }
    let row = common.and_then(|s| s.strip_suffix(b"\n")).ok_or((27, 0))?;
    Ok((mask, row))
}

fn ids(raw: &[u8]) -> impl Iterator<Item = R<u16>> + '_ {
    raw.split(|c| *c == b' ')
        .enumerate()
        .map(|(i, word)| id(word, i))
}

fn id(word: &[u8], i: usize) -> R<u16> {
    if i >= LIMIT {
        return Err((4, i));
    }
    let digits = word.strip_prefix(b"c").ok_or((27, i))?;
    if !(1..=5).contains(&digits.len()) || (digits.len() != 1 && digits[0] == b'0') {
        return Err((27, i));
    }
    let mut id = 0u32;
    for b in digits {
        let d = b.wrapping_sub(b'0');
        if d >= 10 {
            return Err((27, i));
        }
        id = id * 10 + u32::from(d);
    }
    u16::try_from(id).map_err(|_| (27, i))
}

pub struct Literal<'a> {
    rev: [u8; 32],
    mask: u8,
    words: &'a [[u8; 2]],
    bounds: [u16; 2],
}

fn seal(frame: &[u8]) -> [u8; 32] {
    post::seal(LITERAL, &[0; 32], frame)
}
impl<'a> Literal<'a> {
    pub fn open(frame: &'a [u8], approved: &[u8; 32]) -> R<Self> {
        Self::decode(frame, Some(approved))
    }
    pub(in crate::book) fn embedded(frame: &'a [u8], pin: &[u8; 32]) -> R<Self> {
        let view = Self::decode(frame, None)?;
        if view.revision() != *pin {
            return Err((19, 0));
        }
        Ok(view)
    }
    fn decode(frame: &'a [u8], approved: Option<&[u8; 32]>) -> R<Self> {
        if !(HEAD + 2..=MAX_FRAME).contains(&frame.len())
            || frame[..2] != [LITERAL, 1]
            || !(1..=7).contains(&frame[2])
        {
            return Err((27, 0));
        }
        let value = Self::body(
            frame[3..HEAD].try_into().map_err(|_| (27, 0))?,
            frame[2],
            &frame[HEAD..],
        )?;
        if approved.is_some_and(|tag| &seal(frame) != tag) {
            return Err((31, 0));
        }
        Ok(value)
    }
    pub(in crate::book) fn body(rev: [u8; 32], mask: u8, body: &'a [u8]) -> R<Self> {
        let (words, tail) = body.as_chunks::<2>();
        if !tail.is_empty() || !(1..=LIMIT).contains(&words.len()) || !(1..=7).contains(&mask) {
            return Err((27, 0));
        }
        let mut bounds = [u16::MAX, 0];
        for &word in words {
            let x = u16::from_le_bytes(word);
            bounds = [bounds[0].min(x), bounds[1].max(x)];
        }
        Ok(Self {
            rev,
            mask,
            words,
            bounds,
        })
    }
    pub fn revision(&self) -> [u8; 32] {
        self.rev
    }
    pub fn bounds(&self) -> [u16; 2] {
        self.bounds
    }
    pub fn reads(&self) -> usize {
        self.words.len() * self.mask.count_ones() as usize
    }
    fn ids(&self) -> impl Iterator<Item = u16> + '_ {
        self.words.iter().copied().map(u16::from_le_bytes)
    }
    pub fn render(&self, day: u64, read: impl FnMut(u16) -> Option<&'static str>) -> R<Vec<u8>> {
        render::emit(
            self.mask,
            [self.words.len(); 2],
            self.ids().map(|id| (id, 1)),
            day,
            read,
        )
    }
    pub fn indexed(&self, book: &PhaseBook) -> R<Vec<u8>> {
        self.render(0, |k| book.label(k))
    }
}

pub struct Compiled {
    size: usize,
    digest: [u8; 32],
    tag: [u8; 32],
    shape: [usize; 2],
    bounds: [u16; 2],
    frame: Vec<u8>,
}

impl Compiled {
    pub(in crate::book) fn frame(self) -> Vec<u8> {
        self.frame
    }
    pub fn receipt(&self, cap: u64) -> Value {
        let code = self.frame[0];
        let mask = self.frame[2];
        let [n, visits] = self.shape;
        let body = (cap >= self.frame.len() as u64 * 2).then(|| hex::encode(&self.frame));
        json!([
            64,
            OP,
            [self.size, mask, n * mask.count_ones() as usize],
            hex::encode(self.digest),
            [
                64,
                code,
                [mask, n, visits, self.bounds],
                self.frame.len(),
                hex::encode(self.tag),
                body,
                false
            ],
            false
        ])
    }
    pub fn release(self, approved: &[u8; 32]) -> R<([u8; 32], Vec<u8>)> {
        if &self.digest != approved {
            return Err((31, 0));
        }
        Ok((self.tag, self.frame))
    }
}

fn check(
    pin: &[u8; 32],
    mask: u8,
    args: &[u8],
    frame: &[u8],
) -> R<([u8; 32], [usize; 2], [u16; 2])> {
    if frame.get(2) != Some(&mask) {
        return Err((31, 0));
    }
    if frame[0] == super::OP {
        let plan = Plan::embedded(frame, pin)?;
        let seq = plan
            .segments()
            .flat_map(|(id, w)| std::iter::repeat_n(Ok(id), w));
        if !seq.eq(ids(args)) {
            return Err((31, 0));
        }
        Ok((super::seal(frame), plan.shape(), plan.bounds()))
    } else {
        let tag = seal(frame);
        let view = Literal::open(frame, &tag)?;
        if &view.rev != pin || !view.ids().map(Ok).eq(ids(args)) {
            return Err((31, 0));
        }
        Ok((tag, [view.words.len(); 2], view.bounds))
    }
}

fn fold(mut it: impl Iterator<Item = R<u16>>) -> R<(Option<pack::Fold>, usize)> {
    let mut fold = Some(pack::Fold::start(it.next().ok_or((27, 0))??));
    let mut n = 1;
    for item in it {
        let id = item?;
        n += 1;
        if let Some(f) = &mut fold
            && !f.push(id)
        {
            fold = None
        }
    }
    Ok((fold, n))
}

fn lower(pin: &[u8; 32], mask: u8, args: &[u8]) -> R<Vec<u8>> {
    let (fold, n) = fold(ids(args))?;
    let frame = if let Some(v) = fold.and_then(|f| f.compact(pin, mask)) {
        v
    } else {
        let mut out = Vec::with_capacity(HEAD + 2 * n);
        out.extend([LITERAL, 1, mask]);
        out.extend(pin);
        for id in ids(args) {
            out.extend(id?.to_le_bytes())
        }
        out
    };
    Ok(frame)
}

pub fn compile(pin: &[u8; 32], raw: &[u8]) -> R<Compiled> {
    if raw.len() > MAX_INPUT {
        return Err((4, 0));
    }
    let (mask, args) = commands(raw)?;
    let frame = lower(pin, mask, args)?;
    let (tag, shape, bounds) = check(pin, mask, args, &frame)?;
    Ok(Compiled {
        size: raw.len(),
        digest: Sha256::digest(raw).into(),
        tag,
        shape,
        bounds,
        frame,
    })
}

pub fn read(pin: &[u8; 32], input: impl Read) -> R<Compiled> {
    let mut bytes = Vec::new();
    input
        .take(MAX_INPUT as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| (11, 0))?;
    compile(pin, &bytes)
}
pub fn request(revision: &Value, input: impl Read, cap: &Value) -> R<Value> {
    let cap = cap.as_u64().ok_or((27, 4))?;
    Ok(read(&post::revision(revision)?, input)?.receipt(cap))
}
pub(super) fn inline(rev: &Value, text: &Value, cap: &Value) -> R<Value> {
    let cap = cap.as_u64().ok_or((27, 4))?;
    Ok(compile(
        &post::revision(rev)?,
        text.as_str().ok_or((27, 3))?.as_bytes(),
    )?
    .receipt(cap))
}
pub(crate) fn template() -> Value {
    json!(["phase_source",["revision","snapshot_lf","max_hex_B"],
      [1,3,[[64,OP,{"1":[0]},{"1":[1]},{"1":[2]}]],[{"0":[0]}]]])
}
