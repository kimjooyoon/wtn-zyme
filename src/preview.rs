use crate::{Agent, R, Value};
use serde::de::IgnoredAny;
use std::io::Write;

struct Page {
    base: u32,
    count: u16,
    unique: u16,
}

pub struct Rows<'a> {
    bytes: &'a [u8],
    pages: Vec<Page>,
    starts: Vec<u32>,
}

fn digits(n: usize) -> usize {
    n.checked_ilog10().unwrap_or(0) as usize + 1
}

impl<'a> Rows<'a> {
    pub fn index(reply: &'a [u8]) -> Option<Self> {
        if reply.len() > 8 << 20 {
            return None;
        }
        let bytes = reply.strip_suffix(b"\n").unwrap_or(reply);
        let mut index = Self {
            bytes,
            pages: vec![],
            starts: vec![],
        };
        let joined = bytes.strip_prefix(b"[64,118,[");
        let (mut tail, sep, limit) = match joined {
            Some(inner) if bytes.len() <= 262144 => (inner.strip_suffix(b"]]")?, b',', 16),
            Some(_) => return None,
            None => (bytes, b'\n', 512),
        };
        let end = bytes.len() - if joined.is_some() { 2 } else { 0 };
        loop {
            if index.pages.len() == limit {
                return None;
            }
            let n = tail.len();
            tail = tail.strip_prefix(b"[71,")?;
            let k = tail.iter().take(4).position(|&c| c == b',')?;
            let unique = serde_json::from_slice::<u16>(&tail[..k]).ok()?;
            tail = tail[k..].strip_prefix(b",[")?;
            let base = index.starts.len();
            loop {
                if index.starts.len() == base + 512 || !tail.starts_with(b"[") {
                    return None;
                }
                index.starts.push((end - tail.len()) as u32);
                let mut row = serde_json::Deserializer::from_slice(tail).into_iter::<IgnoredAny>();
                row.next()?.ok()?;
                tail = &tail[row.byte_offset()..];
                if let Some(rest) = tail.strip_prefix(b",") {
                    tail = rest;
                } else {
                    break;
                }
            }
            let count = (index.starts.len() - base) as u16;
            index.starts.push((end - tail.len() + 1) as u32);
            tail = tail.strip_prefix(b"]]")?;
            if n - tail.len() > 262144 || !(1..=count).contains(&unique) {
                return None;
            }
            index.pages.push(Page {
                base: base as u32,
                count,
                unique,
            });
            if tail.is_empty() {
                break;
            }
            tail = tail.strip_prefix(&[sep])?;
        }
        if joined.is_some()
            && (index.pages.len() < 2 || index.starts.len() - index.pages.len() > 4096)
        {
            return None;
        }
        Some(index)
    }

    pub fn counts(&self) -> impl ExactSizeIterator<Item = usize> + '_ {
        self.pages.iter().map(|p| p.count as usize)
    }

    pub fn select(&self, [page, start, take, cap]: [usize; 4], out: &mut Vec<u8>) -> R<()> {
        out.clear();
        let p = self.pages.get(page).ok_or((27, 2))?;
        let n = p.count as usize;
        if start >= n {
            return Err((27, 3));
        }
        if !(1..=512).contains(&take) {
            return Err((27, 4));
        }
        if !(64..=4096).contains(&cap) {
            return Err((27, 5));
        }
        let slots = &self.starts[p.base as usize..][..=n];
        let a = slots[start] as usize;
        let room = cap
            - b"[76,,,,,,[],false]\n".len()
            - digits(page)
            - digits(start)
            - digits(n)
            - digits(p.unique as usize);
        let stop = (start + take).min(n);
        let fits = slots[start + 1..=stop].partition_point(|&x| (x as usize - 1 - a) <= room);
        let mut next = start + fits;
        while next > start && (slots[next] as usize - 1 - a) + digits(next) > room {
            next -= 1;
        }
        if next == start {
            return Err((27, 5));
        }
        write!(out, "[76,{page},{start},{n},{},{next},[", p.unique).map_err(|_| (31, 0))?;
        out.extend_from_slice(&self.bytes[a..slots[next] as usize - 1]);
        out.extend_from_slice(b"],false]");
        Ok(())
    }
}

pub(crate) fn request(args: &[Value]) -> R<Value> {
    let [program, page, first, take, cap] = args else {
        return Err((27, 0));
    };
    let mut cut = [0; 4];
    for (i, v) in [page, first, take, cap].iter().enumerate() {
        cut[i] = v.as_u64().ok_or((27, i + 2))? as usize;
    }
    let bytes = Agent::preview_reply(program).ok_or((27, 1))?;
    let rows = Rows::index(&bytes).ok_or((31, 1))?;
    let mut out = vec![];
    rows.select(cut, &mut out)?;
    serde_json::from_slice(&out).map_err(|_| (31, 0))
}
