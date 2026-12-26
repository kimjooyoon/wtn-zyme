use crate::{MATURITY, R, codec::Program};
use lines::Name;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use wtn_zyme::compile;

pub const SPEC: &[u8] = include_bytes!("rank.json");
pub const CHUNK: usize = 1792;

pub enum Cursor {
    Single,
    Funds(Name),
    Orders(Name, Name),
}

impl Cursor {
    pub fn query<'a>(&'a self, source: &Program<'a>) -> R<Program<'a>> {
        let (op, calls) = match self {
            Self::Single => return Err((31, 0)),
            Self::Funds(from) => (0, vec![from.as_str()]),
            Self::Orders(fund, id) => (1, vec![fund.as_str(), id.as_str()]),
        };
        Ok(Program {
            rank: None,
            op,
            calls: crate::codec::Calls {
                names: calls,
                indexed: source.calls.indexed,
            },
            cap: 1,
            ..source.clone()
        })
    }
}

struct Mark {
    cursor: Cursor,
    op: u8,
    start: usize,
    hash: [u8; 32],
}

pub struct Index {
    ratio: [u16; 2],
    marks: Vec<Mark>,
    whole: Sha256,
}

fn choose(n: usize, ratio: [u16; 2]) -> R<usize> {
    let mut contract: Value = serde_json::from_slice(SPEC).map_err(|_| (27, 0))?;
    if contract["base"][1] != deals::hash(MATURITY) || contract["limits"]["chunk"] != CHUNK {
        return Err((31, 0));
    }
    let code: Vec<u8> = serde_json::from_value(contract["code"].take()).map_err(|_| (27, 0))?;
    let policy = compile(&code)?;
    let mut kernel = policy.kernel()?;
    let [a, b] = ratio;
    let &[at] = kernel.apply(&[n as u64, a.into(), b.into()])? else {
        return Err((31, 0));
    };
    if at >= n as u64 {
        return Err((31, 0));
    }
    Ok(at as usize)
}

impl Index {
    pub fn new(ratio: [u16; 2]) -> Self {
        Self {
            ratio,
            marks: Vec::new(),
            whole: Sha256::new(),
        }
    }

    pub fn record(&mut self, cursor: Cursor, op: u8, start: usize, bytes: &[u8]) {
        self.whole.update(bytes);
        self.marks.push(Mark {
            cursor,
            op,
            start,
            hash: Sha256::digest(bytes).into(),
        });
    }

    pub fn select(
        self,
        length: usize,
        tail: &mut Vec<u8>,
        render: impl FnOnce(&Cursor, &mut Vec<u8>) -> R<()>,
    ) -> R<Value> {
        let n = self.marks.len();
        let at = choose(n, self.ratio)?;
        let mark = &self.marks[at];
        let end = self.marks.get(at + 1).map_or(length, |next| next.start);
        let size = end.checked_sub(mark.start).ok_or((31, at))?;
        if size > 1 << 22 {
            return Err((4, at));
        }
        if at + 1 < n {
            tail.clear();
            render(&mark.cursor, tail).map_err(|_| (31, at))?;
        }
        if tail.len() != size || <[u8; 32]>::from(Sha256::digest(&*tail)) != mark.hash {
            return Err((31, at));
        }
        Ok(json!([
            n,
            length,
            lines::to_hex(&self.whole.finalize()),
            [at, mark.op, mark.start, size, lines::to_hex(&mark.hash)]
        ]))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ranks_are_inclusive_and_bounded() {
        for n in [1, 2, 3, 49, 50, 51, 701, 702, 4095, 4096] {
            for [a, b] in [
                [0, 1],
                [1, 1],
                [1, 2],
                [2, 3],
                [32767, 65535],
                [65534, 65535],
                [65535, 65535],
            ] {
                assert_eq!(
                    choose(n, [a, b]),
                    Ok((n * a as usize / b as usize).min(n - 1))
                );
            }
        }
    }

    fn index(ratio: [u16; 2]) -> Index {
        let mut idx = Index::new(ratio);
        idx.record(Cursor::Funds("f".into()), 0, 0, b"[]\n");
        idx.record(Cursor::Orders("f".into(), "o".into()), 1, 3, b"{}\n");
        idx.record(Cursor::Single, 1, 6, b"null\n");
        idx
    }

    #[test]
    fn one_render_must_equal_the_indexed_page() {
        let mut page = b"null\n".to_vec();
        let proof = index([1, 2])
            .select(11, &mut page, |cursor, out| {
                assert!(matches!(cursor,Cursor::Orders(f,o) if f=="f" && o=="o"));
                assert!(out.is_empty());
                out.extend_from_slice(b"{}\n");
                Ok(())
            })
            .unwrap();
        assert_eq!(page, b"{}\n");
        assert_eq!(
            proof,
            json!([
                3,
                11,
                deals::hash(b"[]\n{}\nnull\n"),
                [1, 1, 3, 3, deals::hash(&page)]
            ])
        );
        for wrong in [b"[]\n".as_slice(), b"{}", b"{}\n{}\n"] {
            assert_eq!(
                index([1, 2]).select(11, &mut page, |_, out| {
                    out.extend_from_slice(wrong);
                    Ok(())
                }),
                Err((31, 1))
            );
        }
        assert_eq!(
            index([1, 2]).select(11, &mut page, |_, _| Err((31, 0))),
            Err((31, 1))
        );
    }

    #[test]
    fn tail_reuse_still_checks_each_byte() {
        let mut tail = b"null\n".to_vec();
        let selected = index([1, 1])
            .select(11, &mut tail, |_, _| unreachable!())
            .unwrap();
        assert_eq!(selected[3], json!([2, 1, 6, 5, deals::hash(&tail)]));
        tail[3] = b'0';
        assert_eq!(
            index([1, 1]).select(11, &mut tail, |_, _| unreachable!()),
            Err((31, 2))
        );
    }
}
