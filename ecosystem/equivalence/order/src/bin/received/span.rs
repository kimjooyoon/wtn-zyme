use super::{Cow, Frame, Ledger, R, Request, Value, earn, length, take};
use std::{
    fs::File,
    io::{BufRead, BufReader, Read},
    os::unix::fs::FileExt,
};

pub(in super::super) const SPEC: &[u8] = include_bytes!("../../../received.span.json");
const MISS: (u32, usize) = (31, 5);

pub(super) struct Span<'a> {
    first: u64,
    mode: u8,
    quote: &'a [u8],
    free: u64,
    prefix: usize,
    width: usize,
    anchor: &'a str,
    n: usize,
    order: [u8; 128],
}

impl<'a> Span<'a> {
    pub(super) fn decode(frame: &Frame<'a>) -> R<Self> {
        let spec: Value = serde_json::from_slice(SPEC).map_err(|_| (27, 0))?;
        if spec["base"][1] != deals::hash(super::SPEC) {
            return Err((31, 2));
        }
        let n = frame.n;
        let mut data = frame.data;
        let (first, mode) = super::calls(&mut data, n)?;
        let quote = take(&mut data, 32)?;
        let free = earn::word(&mut data, 0)?;
        let prefix = length(&mut data)?;
        let width = length(&mut data)?;
        if prefix >= width {
            return Err((26, 0));
        }
        let ids = earn::dictionary(&mut data)?;
        let [anchor] = ids.as_slice() else {
            return Err((4, 0));
        };
        let mut order = std::array::from_fn(|i| i as u8);
        if !data.is_empty() {
            if data.len() != n {
                return Err((27, n));
            }
            let mut used = [false; 128];
            for (i, &slot) in data.iter().enumerate() {
                let j = usize::from(slot);
                if j >= n || used[j] {
                    return Err((26, i));
                }
                used[j] = true;
                order[i] = slot;
            }
        }
        Ok(Self {
            first,
            mode,
            quote,
            free,
            prefix,
            width,
            anchor,
            n,
            order,
        })
    }

    pub(super) fn load(&self, file: &File, ledger: &Ledger) -> R<Vec<u8>> {
        if ledger.claim_views()(self.anchor).is_none() {
            return Err(MISS);
        }
        let mut reader = BufReader::new(file.take(1 << 24));
        let needle = format!("offer {} ", self.anchor);
        let offset = locate(&mut reader, needle.as_bytes())?;
        let start = offset.checked_sub(self.prefix).ok_or(MISS)?;
        range(file, start, self.width)
    }

    pub(super) fn request<'s>(&'s self, bytes: &'s [u8]) -> R<Request<'s>> {
        if bytes.len() != self.width || bytes.last() != Some(&b'\n') {
            return Err(MISS);
        }
        let text = str::from_utf8(bytes).map_err(|_| MISS)?;
        let mut offers = Vec::with_capacity(self.n);
        let mut names = Vec::with_capacity(self.n);
        let mut at = 0;
        for row in text.split_terminator('\n') {
            if offers.len() >= 256 || row.contains(['\r', '\0']) {
                return Err(MISS);
            }
            if !row.starts_with('#') {
                let (key, terms) = row
                    .strip_prefix("offer ")
                    .and_then(|s| s.split_once(' '))
                    .ok_or(MISS)?;
                if names.len() == self.n
                    || (names.is_empty() && (at != self.prefix || key != self.anchor))
                    || !terms.is_ascii()
                    || lines::events::name(key, 500).is_err()
                {
                    return Err(MISS);
                }
                names.push(key);
            }
            offers.push(Cow::Borrowed(row));
            at += row.len() + 1;
        }
        if names.len() != self.n {
            return Err(MISS);
        }
        Ok(Request {
            names,
            slots: &self.order[..self.n],
            first: self.first,
            mode: self.mode,
            quote: lines::to_hex(self.quote),
            free: self.free,
            offers,
        })
    }
}

fn locate(reader: &mut impl BufRead, needle: &[u8]) -> R<usize> {
    let mut offset = 0;
    let mut buf = Vec::with_capacity(needle.len());
    loop {
        buf.clear();
        let used = Read::by_ref(reader)
            .take(needle.len() as u64)
            .read_until(b'\n', &mut buf)
            .map_err(|_| MISS)?;
        if used == 0 {
            return Err(MISS);
        }
        if buf == needle {
            return Ok(offset);
        }
        offset += used;
        if buf.last() != Some(&b'\n') {
            offset += reader.skip_until(b'\n').map_err(|_| MISS)?;
        }
    }
}

fn range(file: &File, start: usize, width: usize) -> R<Vec<u8>> {
    if start != 0 {
        let mut prior = [0];
        file.read_exact_at(&mut prior, (start - 1) as u64)
            .map_err(|_| MISS)?;
        if prior[0] != b'\n' {
            return Err(MISS);
        }
    }
    let mut values = vec![0; width];
    file.read_exact_at(&mut values, start as u64)
        .map_err(|_| MISS)?;
    Ok(values)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    #[test]
    fn exact_anchor_across_blocks() {
        let needle = b"offer first ";
        let mut data = b"# offer first \noffer first.2 x\n#".to_vec();
        data.extend([b' '; 16387]);
        data.push(b'\n');
        let at = data.len();
        data.extend(b"offer first buyer 2 seller\n");
        for size in [1, 2, 8, 13, 31, 256, 8192, 65536] {
            let mut reader = BufReader::with_capacity(size, Cursor::new(&data));
            assert_eq!(locate(&mut reader, needle), Ok(at));
            assert_eq!(locate(&mut reader, b"offer missing "), Err(MISS));
        }
    }
}
