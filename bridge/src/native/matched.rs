use super::*;
use std::io::{Read, Write};
use wtn_zyme::book::MAX_EVENTS;

fn requests(mut input: impl BufRead, scope: &Scope) -> R<Vec<u16>> {
    let mut ids = Vec::new();
    let mut row = String::with_capacity(16);
    loop {
        let i = ids.len();
        row.clear();
        let size = input
            .by_ref()
            .take(16)
            .read_line(&mut row)
            .map_err(|_| (13, i))?;
        if size == 0 {
            return if i == 0 { Err((4, 0)) } else { Ok(ids) };
        }
        if i == MAX_EVENTS {
            return Err((4, i));
        }
        let who = row
            .strip_suffix('\n')
            .and_then(|s| s.strip_prefix("balance "))
            .and_then(|s| projection::id(s, 'a'))
            .ok_or((27, i))?;
        scope.permit([0, who, 0, 0], 0, i)?;
        ids.push(who as u16);
    }
}

fn send(
    ids: &[u16],
    cache: bool,
    mut out: impl Write,
    render: impl Fn(u16, &mut Vec<u8>) -> R<()>,
) -> R<()> {
    let mut slots: [Option<(u16, Vec<u8>)>; 64] = std::array::from_fn(|_| None);
    let mut buf = Vec::with_capacity(96);
    for (i, &actor) in ids.iter().enumerate() {
        let slot = &mut slots[actor as usize % 64];
        if let Some((tag, row)) = slot
            && *tag == actor
        {
            out.write_all(row).map_err(|_| (11, i))?;
            continue;
        }
        buf.clear();
        render(actor, &mut buf).map_err(|(c, _)| (c, i))?;
        buf.push(b'\n');
        out.write_all(&buf).map_err(|_| (11, i))?;
        if cache && buf.len() <= 512 {
            let (tag, row) = slot.get_or_insert_with(|| (actor, Vec::new()));
            *tag = actor;
            row.clone_from(&buf);
        }
    }
    out.flush().map_err(|_| (11, ids.len()))
}

impl Host {
    pub fn matched_read(&mut self, project: bool, input: impl BufRead, out: impl Write) -> R<()> {
        let ids = requests(input, &self.scope)?;
        let (guard, _) = self.lock(false)?;
        if project
            && let Ok((doc, _)) = projection::store(&self.file).read_versioned()
            && doc.book.audit(1)[3] == 0
        {
            drop(guard);
            return send(&ids, true, out, |id, row| {
                let [free, earned] = doc.book.balance(id);
                row.extend_from_slice(br#"{"can_withdraw":"#);
                if free == 0 {
                    row.extend_from_slice(b"null");
                } else {
                    write!(row, "{earned}").map_err(|_| (11, 0))?;
                }
                write!(
                    row,
                    r#","has":{},"held":[],"today":0,"who":"a{id}"}}"#,
                    free + earned
                )
                .map_err(|_| (11, 0))
            });
        }
        let (doc, _) = self.store.read_versioned().map_err(|_| (10, 0))?;
        drop(guard);
        let question = deals::TOOL
            .questions
            .iter()
            .find(|q| q.name == "balance")
            .ok_or((26, 0))?;
        send(&ids, project, out, |id, row| {
            let value = (question.answer)(doc, &format!("a{id}")).map_err(|_| (7, 0))?;
            serde_json::to_writer(row, &value).map_err(|_| (11, 0))
        })
    }

    pub fn matched_add(
        &mut self,
        project: bool,
        expected: Revision,
        input: impl Read,
        mut out: impl Write,
    ) -> R<()> {
        let mut rows = String::new();
        let max = MAX_EVENTS * 49;
        input
            .take(max as u64 + 1)
            .read_to_string(&mut rows)
            .map_err(|_| (13, 0))?;
        if rows.is_empty() || rows.len() > max {
            return Err((4, 0));
        }
        let body = rows.strip_suffix('\n').ok_or((13, 0))?;
        let mut names = [0u64; 1024];
        let mut debit = 0;
        let mut n = 0;
        for (i, line) in body.split('\n').enumerate() {
            if i >= MAX_EVENTS {
                return Err((4, i));
            }
            let e @ [op, actor, recipient, amount] = projection::decode(line).ok_or((27, i))?;
            self.scope.permit(e, 3, i)?;
            debit += amount;
            if debit > self.scope.remaining || i as u64 >= self.scope.writes {
                return Err((18, i));
            }
            n += 1;
            if matches!(op, 2 | 3 | 7) {
                let id = if op == 7 { recipient } else { actor } as usize;
                names[id / 64] |= 1 << (id % 64);
            }
        }
        let (guard, size) = self.lock(true)?;
        let mut store = projection::store(&self.file);
        let (snapshot, current) = store.read_versioned().map_err(|_| (26, 0))?;
        if revision(&current)? != expected {
            return Err((19, 0));
        }
        if snapshot.book.len() + n > MAX_EVENTS {
            return Err((26, 0));
        }
        snapshot
            .check(body.split_once('\n').map_or(body, |p| p.0))
            .map_err(|_| (7, 0))?;
        if size > 0 {
            let (doc, rev) = self.store.read_versioned().map_err(|_| (10, 0))?;
            if current != rev {
                return Err((19, 0));
            }
            for (chunk, mut bits) in names.into_iter().enumerate() {
                while bits != 0 {
                    let id = chunk * 64 + bits.trailing_zeros() as usize;
                    let who = name!("a{id}");
                    if !doc.knows(&who) && doc.like(&who).is_some() {
                        return Err((7, 0));
                    }
                    bits &= bits - 1;
                }
            }
        }
        drop(guard);
        self.commit_at(&rows, &current, project.then_some(store))?;
        writeln!(out, "{{\"added\":{n}}}")
            .and_then(|_| out.flush())
            .map_err(|_| (21, 0))
    }
}
