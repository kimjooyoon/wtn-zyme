use super::{
    Frame, Kernel, Ledger, R, Scope, Value, earn, inspect, json, length, policy, respond, take,
};
use std::collections::BTreeMap;

pub(super) const SPEC: &[u8] = include_bytes!("../../../received.pages.json");
pub(super) const CODE: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/20"));

#[derive(PartialEq)]
enum Mode {
    Reads,
    Claims,
    Both,
}

struct List<'a> {
    keys: Vec<&'a str>,
    indices: Vec<u8>,
    first: u64,
    mode: Mode,
    same: bool,
    budget: u32,
}

struct Session<'a> {
    ledger: &'a Ledger,
    reader: inspect::Reader<'a>,
    limit: Kernel<'a>,
    messages: [String; 3],
    revision: &'a str,
}

#[derive(Default)]
struct Page {
    originals: BTreeMap<u64, usize>,
    texts: BTreeMap<String, usize>,
    facts: BTreeMap<u64, (usize, String)>,
}

impl<'a> List<'a> {
    fn decode(mut data: &'a [u8], n: usize) -> R<Self> {
        let keys = earn::dictionary(&mut data)?;
        let first = earn::word(&mut data, 0)?;
        if !(1..1 << 53).contains(&first) {
            return Err((26, 0));
        }
        let room = (1u64 << 53) - first;
        if n as u64 > room {
            return Err((26, room as usize));
        }
        let mode = match take(&mut data, 1)?[0] {
            0 => Mode::Reads,
            1 => Mode::Claims,
            2 => Mode::Both,
            _ => return Err((26, 0)),
        };
        let same = take(&mut data, 1)?[0];
        let budget = u32::from_le_bytes(take(&mut data, 4)?.try_into().map_err(|_| (27, 0))?);
        if same > 1 || budget > 1 << 20 {
            return Err((26, 0));
        }
        let count = length(&mut data)?;
        if count > 256 {
            return Err((4, 0));
        }
        let indices = if count == 0 {
            (0..keys.len()).map(|i| i as u8).collect()
        } else {
            let indices = take(&mut data, count)?;
            let mut used = [false; 256];
            for (i, &k) in indices.iter().enumerate() {
                if usize::from(k) >= keys.len() {
                    return Err((26, i));
                }
                used[usize::from(k)] = true;
            }
            if let Some(i) = used[..keys.len()].iter().position(|&seen| !seen) {
                return Err((26, i));
            }
            indices.to_vec()
        };
        if !data.is_empty() {
            return Err((27, n));
        }
        Ok(Self {
            keys,
            indices,
            first,
            mode,
            same: same == 1,
            budget,
        })
    }

    fn query(&self, mut session: Session<'_>, n: usize) -> R<Vec<u8>> {
        for (i, key) in self.keys.iter().enumerate() {
            if !key.is_ascii() && session.ledger.find(key).is_none() {
                return Err((26, i));
            }
        }
        let mut out = Vec::new();
        let mut items = Vec::new();
        let mut start = 0;
        for page in 0..n {
            let mut seen = Page::default();
            let mut access = 0;
            let id = self.first + page as u64;
            items.clear();
            items.push(b'[');
            for (position, &index) in self.indices[start..].iter().enumerate() {
                let key = self.keys[usize::from(index)];
                let (row, withheld) = seen.item(&mut session, self, key, position)?;
                let before = items.len();
                serde_json::to_writer(&mut items, &row).map_err(|_| (27, page))?;
                let &[needed, note, action, next] = session.limit.apply(&[
                    before as u64,
                    (items.len() - before) as u64,
                    self.budget.into(),
                    position as u64,
                    u64::from(withheld),
                    access,
                    (self.indices.len() - start - position) as u64,
                ])?
                else {
                    return Err((26, page));
                };
                access = note;
                match action {
                    0 => {
                        items.push(b',');
                        continue;
                    }
                    1 => items.push(b']'),
                    2 if next > 0 && next == position as u64 => {
                        items.truncate(before);
                        *items.last_mut().ok_or((26, page))? = b']';
                    }
                    3 => {
                        let [_, left, right] = &session.messages;
                        let text = format!("{left}{needed}{right}");
                        let error = json!({"isError":true,"content":[{"type":"text","text":text}]});
                        respond(&mut out, id, &error, page)?;
                        return Ok(out);
                    }
                    4 => return Err((4, page)),
                    _ => return Err((26, page)),
                }
                out.extend_from_slice(br#"{"id":"#);
                out.extend_from_slice(id.to_string().as_bytes());
                out.extend_from_slice(
                    br#","jsonrpc":"2.0","result":{"content":[],"structuredContent":{"#,
                );
                if access == 1 {
                    out.extend_from_slice(br#""access":"#);
                    serde_json::to_writer(&mut out, &session.messages[0])
                        .map_err(|_| (27, page))?;
                    out.push(b',');
                }
                out.extend_from_slice(br#""items":"#);
                out.extend_from_slice(&items);
                if self.budget != 0 {
                    out.extend_from_slice(br#","next_index":"#);
                    if next == 0 {
                        out.extend_from_slice(b"null");
                    } else {
                        out.extend_from_slice(next.to_string().as_bytes());
                    }
                }
                out.extend_from_slice(br#","revision":"#);
                serde_json::to_writer(&mut out, session.revision).map_err(|_| (27, page))?;
                out.extend_from_slice(b"}}}\n");
                if out.len() > 1 << 18 {
                    return Err((4, page));
                }
                if next == 0 {
                    return Ok(out);
                }
                start += next as usize;
                break;
            }
        }
        Ok(out)
    }
}

impl Page {
    fn item(
        &mut self,
        session: &mut Session<'_>,
        request: &List<'_>,
        id: &str,
        i: usize,
    ) -> R<(Value, bool)> {
        let db = session.ledger;
        let error = |message: String| (json!({"error":message, "id":id}), false);
        let (claim, mut row) = if request.mode == Mode::Reads {
            match db.find(id) {
                Some(claim) if claim.content.is_some() => (claim, Value::Null),
                _ => return Ok(error(db.content(id).err().ok_or((11, i))?)),
            }
        } else {
            match db.inspect(id) {
                Ok(pair) => pair,
                Err(message) => return Ok(error(message)),
            }
        };
        let permission =
            session
                .reader
                .project(&claim, (request.mode != Mode::Reads).then_some(&mut row), i)?;
        if request.mode == Mode::Claims {
            return Ok((row, false));
        }
        let value = match (permission, claim.content) {
            (0, None) if request.mode == Mode::Both => Value::Null,
            (2, Some(origin)) if !id.contains('.') => {
                let facts = match self.facts.entry(origin) {
                    std::collections::btree_map::Entry::Occupied(saved) => saved.into_mut(),
                    std::collections::btree_map::Entry::Vacant(slot) => {
                        let text = db.content(id).map_err(|_| (11, i))?;
                        slot.insert((text.len(), deals::hash(text.as_bytes())))
                    }
                };
                let mut data = json!({"withheld":"not_paid","bytes":facts.0,"sha256":facts.1});
                if claim.proof.starts_with("check-") {
                    data["proof"] = claim.proof.as_str().into();
                }
                data
            }
            (1, Some(origin)) => {
                if let Some(&first) = self.originals.get(&origin) {
                    first.into()
                } else {
                    let text = db.content(id).map_err(|_| (11, i))?;
                    let first = if request.same {
                        *self.texts.entry(text.clone()).or_insert(i)
                    } else {
                        i
                    };
                    self.originals.insert(origin, first);
                    if first == i {
                        Value::String(text)
                    } else {
                        first.into()
                    }
                }
            }
            _ => return Err((26, i)),
        };
        if request.mode == Mode::Both {
            row["text"] = value;
        } else {
            row = value;
        }
        Ok((row, permission == 2))
    }
}

pub(super) fn run(frame: Frame<'_>, actor: &str) -> R<Vec<u8>> {
    let list = List::decode(frame.data, frame.n)?;
    let mut spec: Value = serde_json::from_slice(SPEC).map_err(|_| (27, 0))?;
    if spec["base"][1] != deals::hash(earn::SPEC) {
        return Err((31, 2));
    }
    earn::verify()?;
    let plan = policy(&spec, CODE, 7, 4)?;
    let projection = inspect::Policy::load()?;
    let raw: [Vec<u8>; 3] = serde_json::from_value(spec["messages"].take()).map_err(|_| (27, 0))?;
    let [note, left, right] = raw.map(String::from_utf8);
    let messages = [
        note.map_err(|_| (27, 0))?,
        left.map_err(|_| (27, 0))?,
        right.map_err(|_| (27, 0))?,
    ];
    Scope::open(true)?.paired(&frame.versions, |_, ledger| {
        list.query(
            Session {
                ledger,
                reader: projection.reader(ledger, actor)?,
                limit: plan.kernel()?,
                messages,
                revision: &frame.versions[1],
            },
            frame.n,
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prefix_and_disclosure() {
        let spec: Value = serde_json::from_slice(SPEC).unwrap();
        let plan = policy(&spec, CODE, 7, 4).unwrap();
        let mut k = plan.kernel().unwrap();
        for (prefix, count) in [(1, 0), (3, 1), (300, 2), (65535, 99), (262140, 255)] {
            for bytes in [1, 2, 3, 4, 128, 4096, 24578] {
                let needed = prefix + bytes + 1;
                for limit in [0, 1, needed - 1, needed, needed + 1, 1 << 20] {
                    for flags in 0u64..4 {
                        for left in [1, 2, 256] {
                            let (action, next) = match () {
                                _ if limit != 0 && needed > limit && count == 0 => (3, 0),
                                _ if limit != 0 && needed > limit => (2, count),
                                _ if needed > 1 << 18 => (4, 0),
                                _ if left == 1 => (1, 0),
                                _ => (0, 0),
                            };
                            assert_eq!(
                                k.apply(&[
                                    prefix,
                                    bytes,
                                    limit,
                                    count,
                                    flags & 1,
                                    flags >> 1,
                                    left
                                ])
                                .unwrap(),
                                [needed, u64::from(flags != 0), action, next]
                            );
                        }
                    }
                }
            }
        }
        assert!(k.apply(&[u64::MAX, 1, 1, 1, 0, 0, 1]).is_err());
    }
}
