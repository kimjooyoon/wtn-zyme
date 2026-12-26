use super::*;
use std::io::{Read, Write};
use wtn_zyme::book::{
    MAX_EVENTS,
    held::Held,
    post::{Binding, Reads},
};

type Query = (u16, Option<u16>);
type Slot = Option<(Query, Box<[u8]>)>;

fn requests<T: BufRead>(
    mut input: T,
    scope: &Scope,
    mut binding: Option<&mut Binding>,
) -> R<impl ExactSizeIterator<Item = Query> + use<T>> {
    let mut ids = Reads::default();
    let mut row = String::with_capacity(23);
    loop {
        let i = ids.layout()[0];
        row.clear();
        let size = input
            .by_ref()
            .take(23)
            .read_line(&mut row)
            .map_err(|_| (13, i))?;
        if size == 0 {
            if i == 0 {
                return Err((4, 0));
            }
            break;
        }
        if i == MAX_EVENTS {
            return Err((4, i));
        }
        if let Some(h) = binding.as_deref_mut() {
            h.extend(row.as_bytes());
        }
        let arg = row
            .strip_suffix('\n')
            .and_then(|s| s.strip_prefix("balance "))
            .ok_or((27, i))?;
        let (who, from) = if let Some((who, from)) = arg.split_once(' ') {
            let id = projection::id(from, 'c').ok_or((27, i))?;
            (who, Some(id as u16))
        } else {
            (arg, None)
        };
        let who = projection::id(who, 'a').ok_or((27, i))?;
        scope.permit([0, who, 0, 0], 0, i)?;
        ids.push(who as u16, from)?;
    }
    Ok(ids.replay())
}

fn send(
    ids: impl ExactSizeIterator<Item = Query>,
    cache: bool,
    mut out: impl Write,
    render: impl Fn(Query, &mut Vec<u8>) -> R<()>,
) -> R<()> {
    let n = ids.len();
    let mut slots: [Slot; 64] = std::array::from_fn(|_| None);
    let mut pages: [Slot; 64] = std::array::from_fn(|_| None);
    let mut remaining = 65536;
    let mut buf = Vec::with_capacity(96);
    for (i, query) in ids.enumerate() {
        let lane = query.0 as usize % 64;
        let bytes = if let Some((_, row)) = slots[lane]
            .as_ref()
            .filter(|s| s.0 == query)
            .or_else(|| pages[lane].as_ref().filter(|s| s.0 == query))
        {
            &row[..]
        } else {
            buf.clear();
            render(query, &mut buf).map_err(|(c, _)| (c, i))?;
            buf.push(b'\n');
            if cache && buf.len() <= 512 {
                slots[lane] = Some((query, buf.as_slice().into()));
            } else if cache && buf.len() <= 8192 {
                let slot = &mut pages[lane];
                let space = remaining + slot.as_ref().map_or(0, |(_, row)| row.len());
                if buf.len() <= space {
                    remaining = space - buf.len();
                    *slot = Some((query, buf.as_slice().into()));
                }
            }
            buf.as_slice()
        };
        out.write_all(bytes).map_err(|_| (11, i))?;
    }
    out.flush().map_err(|_| (11, n))
}

fn holdings(
    view: &Held<'_>,
    who: u16,
    from: Option<u16>,
    row: &mut Vec<u8>,
) -> std::io::Result<()> {
    let (items, more) = view.page(who, from.unwrap_or(0));
    for (i, [claim, free, earned]) in items.enumerate() {
        if i > 0 {
            row.push(b',')
        }
        row.extend_from_slice(br#"{"amount":null,"bond":null,"by":"","claim":"c"#);
        write!(
            row,
            r#"{claim}","due_on_day":null,"payer":"a{who}","phase":"offered","reward":"#
        )?;
        match (free, earned) {
            (0, n) => write!(row, "{n}")?,
            (n, 0) => write!(row, r#"{{"earned":null,"free":{n}}}"#)?,
            (x, y) => write!(row, r#"{{"earned":{y},"free":{x}}}"#)?,
        }
        row.extend_from_slice(br#","stake":null}"#);
    }
    if let Some(id) = more {
        write!(row, r#",{{"more":"balance a{who} c{id}"}}"#)?;
    }
    Ok(())
}

fn projected(
    doc: &projection::Projection,
    ids: impl ExactSizeIterator<Item = Query>,
    out: impl Write,
) -> R<()> {
    let view = doc.book.holdings();
    send(ids, true, out, |(id, from), row| {
        let [free, earned] = doc.book.balance(id);
        row.extend_from_slice(br#"{"can_withdraw":"#);
        if free == 0 {
            row.extend_from_slice(b"null");
        } else {
            write!(row, "{earned}").map_err(|_| (11, 0))?;
        }
        write!(row, r#","has":{},"held":["#, free + earned).map_err(|_| (11, 0))?;
        holdings(&view, id, from, row).map_err(|_| (11, 0))?;
        write!(row, r#"],"today":0,"who":"a{id}"}}"#).map_err(|_| (11, 0))
    })
}
fn native(
    doc: &Ledger,
    ids: impl ExactSizeIterator<Item = Query>,
    cache: bool,
    out: impl Write,
) -> R<()> {
    let question = deals::TOOL
        .questions
        .iter()
        .find(|q| q.name == "balance")
        .ok_or((26, 0))?;
    send(ids, cache, out, |(id, from), row| {
        let arg = match from {
            None => format!("a{id}"),
            Some(c) => format!("a{id} c{c}"),
        };
        let value = (question.answer)(doc, &arg).map_err(|_| (7, 0))?;
        serde_json::to_writer(row, &value).map_err(|_| (11, 0))
    })
}

struct Writes<'a> {
    rows: &'a str,
    n: usize,
    names: Vec<u64>,
}
fn validate<'a>(rows: &'a str, scope: &Scope) -> R<Writes<'a>> {
    let body = rows.strip_suffix('\n').ok_or((13, 0))?;
    let mut names = Vec::new();
    let mut debit = 0;
    let mut n = 0;
    for (i, line) in body.split('\n').enumerate() {
        if i >= MAX_EVENTS {
            return Err((4, i));
        }
        let e @ [op, actor, recipient, amount] = projection::decode(line).ok_or((27, i))?;
        scope.permit(e, 3, i)?;
        debit += amount;
        if debit > scope.remaining || i as u64 >= scope.writes {
            return Err((18, i));
        }
        n += 1;
        if matches!(op, 2 | 3 | 7) {
            let id = if op == 7 { recipient } else { actor } as usize;
            let chunk = id / 64;
            if chunk >= names.len() {
                names.resize((chunk + 1).next_power_of_two(), 0u64);
            }
            names[chunk] |= 1 << (id % 64);
        }
    }

    Ok(Writes { rows, n, names })
}
fn targets(names: &[u64]) -> impl Iterator<Item = u16> + '_ {
    names.iter().enumerate().flat_map(|(chunk, &word)| {
        let mut bits = word;
        std::iter::from_fn(move || {
            if bits == 0 {
                return None;
            }
            let id = chunk * 64 + bits.trailing_zeros() as usize;
            bits &= bits - 1;
            Some(id as u16)
        })
    })
}

fn funded(book: &wtn_zyme::book::Book<64, true>, names: &[u64]) -> bool {
    targets(names).all(|id| book.balance(id) != [0, 0])
}

impl Host {
    pub fn matched_read(&mut self, project: bool, input: impl BufRead, out: impl Write) -> R<()> {
        let ids = requests(input, &self.scope, None)?;
        let (guard, _) = self.lock(false)?;
        if project && let Ok((doc, _)) = projection::store(&self.file).read_versioned() {
            drop(guard);

            return projected(doc, ids, out);
        }
        let (doc, _) = self.store.read_versioned().map_err(|_| (10, 0))?;
        drop(guard);
        native(doc, ids, project, out)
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

        let batch = validate(&rows, &self.scope)?;
        let n = batch.n;
        self.commit_matched(project, expected, batch)?;
        writeln!(out, "{{\"added\":{n}}}")
            .and_then(|_| out.flush())
            .map_err(|_| (21, 0))
    }
    fn commit_matched(
        &mut self,
        project: bool,
        expected: Revision,
        batch: Writes<'_>,
    ) -> R<(String, Store<projection::Projection>)> {
        let Writes { rows, n, names } = batch;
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
            .check(rows.split_once('\n').ok_or((13, 0))?.0)
            .map_err(|_| (7, 0))?;
        if size > 0 && (!project || !funded(&snapshot.book, &names)) {
            let (doc, rev) = self.store.read_versioned().map_err(|_| (10, 0))?;
            if current != rev {
                return Err((19, 0));
            }
            for id in targets(&names) {
                let who = name!("a{id}");
                if !doc.knows(&who) && doc.like(&who).is_some() {
                    return Err((7, 0));
                }
            }
        }
        drop(guard);

        let rev = self.commit_at(rows, &current, project.then_some(&mut store))?;
        Ok((hex::encode(rev), store))
    }
    pub fn commit_view(
        dir: &Path,
        scope: Scope,
        mode: u8,
        expected: Revision,
        tag: Revision,
        mut input: impl BufRead,
        out: impl Write,
    ) -> R<()> {
        if !matches!(mode, 74 | 76) {
            return Err((31, 0));
        }
        let mut rows = String::new();
        for i in 0..=MAX_EVENTS {
            match input.fill_buf().map_err(|_| (13, i))?.first() {
                Some(b'b') if i > 0 => break,
                None if i == 0 => return Err((4, 0)),
                None | Some(b'b') => return Err((27, i)),
                _ if i == MAX_EVENTS => return Err((4, i)),
                _ => {}
            }
            input
                .by_ref()
                .take(49)
                .read_line(&mut rows)
                .map_err(|_| (13, i))?;
            if !rows.ends_with('\n') {
                return Err((27, i));
            }
        }
        let mut hash = Binding::new(mode, &expected, rows.as_bytes());
        let ids = requests(input, &scope, Some(&mut hash))?;
        if hash.finish() != tag {
            return Err((31, 0));
        }
        Self::commit_read(dir, scope, mode, expected, rows, ids, out)
    }
    pub fn commit_program(
        dir: &Path,
        scope: Scope,
        expected: Revision,
        tag: Revision,
        input: impl Read,
        out: impl Write,
    ) -> R<()> {
        use wtn_zyme::book::program::{MAX_FRAME, Program};
        let mut frame = Vec::with_capacity(1024);
        input
            .take(MAX_FRAME as u64 + 1)
            .read_to_end(&mut frame)
            .map_err(|_| (13, 0))?;
        let program = Program::open(&expected, &tag, &frame)?;
        drop(frame);
        for (i, &(who, _)) in program.pattern().iter().enumerate() {
            scope.permit([0, who.into(), 0, 0], 0, i)?;
        }
        let (rows, ids) = program.into_parts();
        Self::commit_read(dir, scope, 76, expected, rows, ids, out)
    }
    fn commit_read(
        dir: &Path,
        scope: Scope,
        mode: u8,
        expected: Revision,
        rows: String,
        ids: impl ExactSizeIterator<Item = Query>,
        mut out: impl Write,
    ) -> R<()> {
        let batch = validate(&rows, &scope)?;
        let n = batch.n;
        let mut host = Self::open(dir, scope)?;
        let (rev, mut store) = host.commit_matched(mode == 76, expected, batch)?;
        drop(rows);
        let mut ack = || writeln!(out, "{{\"added\":{n}}}").map_err(|_| (21, 0));
        if mode == 76 {
            let doc = store.retained(&rev).map_err(|_| (21, 0))?.ok_or((21, 0))?;
            ack()?;
            projected(doc, ids, out)
        } else {
            let doc = host
                .store
                .retained(&rev)
                .map_err(|_| (21, 0))?
                .ok_or((21, 0))?;
            ack()?;
            native(doc, ids, false, out)
        }
        .map_err(|(_, i)| (21, i))
    }
}

#[test]
fn funded_targets_are_checked_before_the_first_write() {
    let scope = Scope::parse(
        "3",
        &[
            511,
            0,
            65535,
            0,
            65535,
            0,
            65535,
            1 << 56,
            4000000000,
            65536,
        ]
        .map(|v: u64| v.to_string()),
    )
    .unwrap();
    let names = |s| validate(s, &scope).unwrap().names;
    let mut book = wtn_zyme::book::Book::<64, true>::default();
    let ids =
        names("deposit a0 1\ngrant a63 1\npay a12 a64 2\npay a13 a65535 3\ndeposit a65535 3\n");
    assert!(targets(&ids).eq([0, 63, 64, 65535]));
    assert!(funded(
        &book,
        &names("offer c5 a2 4\ncancel c5 a2\nwithdraw a2 2\n")
    ));
    for id in [0, 63, 64, 65535] {
        assert!(!funded(&book, &ids));
        assert_eq!(book.apply([2 + (id & 1), id, 0, 5]).unwrap()[0], 1);
    }
    assert!(funded(&book, &ids));
    assert_eq!(book.apply([4, 64, 0, 5]).unwrap()[0], 1);
    assert!(!funded(&book, &ids));
    assert!(!funded(&book, &names("deposit a64 5\npay a63 a64 3\n")));
    assert!(funded(&book, &names("pay a64 a63 3\n")));
    let bits = vec![u64::MAX; 1024];
    assert!(targets(&bits).eq(0..=u16::MAX));
}
