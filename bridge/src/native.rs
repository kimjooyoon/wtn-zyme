mod compact;
mod feedback;
mod matched;
mod projection;
mod publish;
mod snapshot;
use crate::{
    R, Revision,
    packet::Request,
    scope::{Scope, valid},
};
use deals::{Ledger, Phase, Place, Purse};
use lines::{Document, Store, name};
use std::{
    cell::{Cell, RefCell},
    fs::{self, File},
    io::{BufRead, BufReader, ErrorKind},
    os::unix::fs::{FileExt, MetadataExt, OpenOptionsExt},
    path::{Path, PathBuf},
};
use wtn_zyme::book::{Event, Receipt};

pub type Reply = (u8, Revision, u64, u64, u64, u64, Vec<Receipt>);

fn purse(doc: &Ledger, who: u64) -> Purse {
    doc.purse(&Place::Person(name!("a{who}")))
}

fn row(doc: &Ledger, evt @ [op, who, arg, _]: Event, extended: bool) -> Receipt {
    if !valid(evt, extended) {
        return [0; 11];
    }
    let mut phase = 0;
    let mut reward = Purse::default();
    if matches!(op, 1 | 5 | 6 | 8)
        && let Some(c) = doc.find(&name!("c{arg}"))
    {
        phase = match c.phase {
            Phase::Offered => 1,
            Phase::Cancelled => 2,
            Phase::Open if extended => 3,
            _ => return [0; 11],
        };
        reward = c.reward;
    }
    let p = purse(doc, who);
    let to = if op == 7 {
        purse(doc, arg)
    } else {
        Purse::default()
    };
    let fees = doc.purse(&Place::Fees);
    [
        1,
        p.free,
        p.earned,
        phase,
        reward.free,
        reward.earned,
        to.free,
        to.earned,
        fees.free,
        fees.earned,
        doc.purse(&Place::Withdrawn).earned,
    ]
}

fn statement(text: &mut String, e @ [op, ..]: Event) -> Option<()> {
    if op == 8 {
        wtn_zyme::book::post::claim_statement(text, e)
    } else {
        wtn_zyme::book::post::statement(text, e)
    }
}

fn standing(doc: &Ledger, who: u64, id: u64) -> Option<(bool, u64)> {
    let c = doc.active_claim(&name!("c{id}"))?;
    (c.phase == Phase::Offered && c.by.is_empty() && c.proof.is_empty())
        .then(|| (c.payer == name!("a{who}").as_str(), deals::bond(c.amount)))
}

fn eligible(doc: &Ledger, [op, who, arg, n]: Event) -> Option<()> {
    match op {
        6 => standing(doc, who, arg)?.0.then_some(()),
        8 => (standing(doc, who, arg)? == (false, n)).then_some(()),
        _ => Some(()),
    }
}

fn line(text: &mut String, doc: &Ledger, event: Event) -> Option<()> {
    eligible(doc, event)?;
    statement(text, event)
}

#[derive(Default)]
struct Batch {
    text: String,
    lengths: Vec<u8>,
    debit: u64,
    count: u64,
    preview: Vec<Receipt>,
}

impl Batch {
    fn stage(doc: &mut Ledger, req: &Request, scope: &Scope, mut at: u64) -> R<Self> {
        let mut batch = Self::default();
        batch.lengths.reserve_exact(req.events.len());
        batch.text.reserve_exact(req.events.len() * 16);
        if req.mode == 1 {
            batch.preview.reserve_exact(req.events.len());
        }
        for i in 0..req.events.len() {
            batch.push(doc, req.events[i], req.extended, scope, &mut at)?;
            if req.mode == 1 {
                let value = batch.observe(doc, req, i);
                batch.preview.push(value);
            }
        }
        doc.settle();
        Ok(batch)
    }

    fn push(
        &mut self,
        doc: &mut Ledger,
        evt: Event,
        extended: bool,
        scope: &Scope,
        at: &mut u64,
    ) -> R<()> {
        let start = self.text.len();
        let size = if valid(evt, extended)
            && line(&mut self.text, doc, evt).is_some()
            && doc.add(*at, &self.text[start..]).is_ok()
        {
            let size =
                u8::try_from(self.text.len() - start).map_err(|_| (4, self.lengths.len()))?;
            self.debit += evt[3];
            self.count += 1;
            if self.debit > scope.remaining || self.count > scope.writes {
                return Err((18, self.lengths.len()));
            }
            *at += u64::from(size) + 1;
            size
        } else {
            self.text.truncate(start);
            0
        };
        self.lengths.push(size);
        Ok(())
    }

    fn observe(&self, doc: &Ledger, req: &Request, i: usize) -> Receipt {
        let evt = req.events[i];
        if evt[0] > 1 && self.lengths[i] == 0 {
            [0; 11]
        } else {
            row(doc, evt, req.extended)
        }
    }

    fn commit(
        &self,
        store: &mut Store<Ledger>,
        rev: &str,
        req: &Request,
    ) -> R<(String, Vec<Receipt>)> {
        let mut rest = self.text.as_str();
        let parts: Vec<_> = self
            .lengths
            .iter()
            .map(|&size| {
                let (line, tail) = rest.split_at(usize::from(size));
                rest = tail;
                line
            })
            .collect();
        let cursor = Cell::new(0usize);
        let receipts = RefCell::new(Vec::with_capacity(parts.len()));
        let (next, ()) = store
            .add_parts_observed(
                &parts,
                rev,
                |doc| {
                    let j = cursor.get();
                    cursor.set(j + 1);
                    if j != 0 {
                        receipts.borrow_mut().push(self.observe(doc, req, j - 1));
                    }
                },
                |_, _| (),
            )
            .map_err(|e| {
                if e.starts_with("ledger_changed:") {
                    (19, 0)
                } else {
                    (21, 0)
                }
            })?;
        let rows = receipts.into_inner();
        if rows.len() != parts.len() {
            return Err((21, 0));
        }
        Ok((next, rows))
    }
}

pub struct Host {
    file: PathBuf,
    identity: (u64, u64),
    scope: Scope,
    store: Store<Ledger>,
    reader: Option<Box<Store<projection::Projection>>>,
    staged: Option<(Revision, Ledger)>,
    uncertain: bool,
}

fn store(file: &Path) -> Store<Ledger> {
    Store::with_keys(file.to_str().unwrap(), file.to_owned()).with_sync()
}

fn identity(path: &Path) -> R<(u64, u64)> {
    let info = fs::symlink_metadata(path).map_err(|_| (11, 0))?;
    if !info.is_file() || info.nlink() != 1 {
        return Err((18, 0));
    }
    Ok((info.dev(), info.ino()))
}

fn revision(hex: &str) -> R<Revision> {
    let mut r = [0; 32];
    hex::decode_to_slice(hex, &mut r).map_err(|_| (11, 0))?;
    Ok(r)
}

impl Host {
    pub fn open(dir: &Path, scope: Scope) -> R<Self> {
        Self::access(dir, scope, true)
    }

    fn access(dir: &Path, scope: Scope, create: bool) -> R<Self> {
        let file = dir
            .canonicalize()
            .map_err(|_| (11, 0))?
            .join("market.deals");
        file.to_str().ok_or((11, 0))?;
        if create
            && scope.writable()
            && let Err(e) = File::options()
                .create_new(true)
                .write(true)
                .mode(0o600)
                .open(&file)
            && e.kind() != ErrorKind::AlreadyExists
        {
            return Err((11, 0));
        }
        let identity = identity(&file)?;
        Ok(Self {
            store: store(&file),
            reader: None,
            file,
            identity,
            scope,
            staged: None,
            uncertain: false,
        })
    }

    fn lock(&self, writing: bool) -> R<(File, u64)> {
        if identity(&self.file)? != self.identity {
            return Err((18, 0));
        }
        let guard = File::open(&self.file).map_err(|_| (11, 0))?;
        guard.lock_shared().map_err(|_| (11, 0))?;
        let meta = guard.metadata().map_err(|_| (11, 0))?;
        if (meta.dev(), meta.ino()) != self.identity {
            return Err((18, 0));
        }
        let size = meta.len();
        if size > 0 {
            let mut last = [0];
            guard
                .read_exact_at(&mut last, size - 1)
                .map_err(|_| (11, 0))?;
            if last[0] != b'\n' {
                return Err((10, 0));
            }
            if writing {
                for line in BufReader::new(&guard).lines() {
                    let line = line.map_err(|_| (10, 0))?;
                    if let Some(word) = line
                        .split_whitespace()
                        .next()
                        .filter(|w| !w.starts_with('#'))
                    {
                        if word == "key" {
                            return Err((18, 0));
                        }
                        break;
                    }
                }
            }
        }
        Ok((guard, size))
    }

    fn response(
        &self,
        mode: u8,
        rev: Revision,
        debit: u64,
        count: u64,
        rows: Vec<Receipt>,
    ) -> Reply {
        (
            mode,
            rev,
            self.scope.remaining,
            self.scope.writes,
            debit,
            count,
            rows,
        )
    }

    pub fn execute(&mut self, req: &Request) -> R<Reply> {
        self.scope.authorize(req)?;
        let mode = req.mode;
        let writing = req
            .events
            .iter()
            .any(|&e| e[0] >= 2 && valid(e, req.extended));
        if writing && self.uncertain {
            return Err((21, 0));
        }
        let (guard, at) = self.lock(writing)?;
        let (doc, version) = self.store.read_versioned().map_err(|_| (10, 0))?;
        let rev = revision(&version)?;
        if req.expected.is_some_and(|r| r != rev) {
            return Err((19, 0));
        }
        if !writing {
            let rows = req
                .events
                .iter()
                .map(|&e| row(doc, e, req.extended))
                .collect();
            return Ok(self.response(mode, rev, 0, 0, rows));
        }
        let mut staged = match self.staged.take() {
            Some((r, doc)) if r == rev => doc,
            _ if at == 0 => Ledger::default(),
            _ => store(&self.file).suppose("", "").map_err(|_| (10, 0))?,
        };
        drop(guard);
        let batch = Batch::stage(&mut staged, req, &self.scope, at)?;
        if mode == 1 {
            return Ok(self.response(mode, rev, batch.debit, batch.count, batch.preview));
        }
        if batch.count == 0 {
            let rows = (0..req.events.len())
                .map(|i| batch.observe(doc, req, i))
                .collect();
            return Ok(self.response(mode, rev, 0, 0, rows));
        }
        self.finish(req, batch, staged, &version)
    }

    fn finish(&mut self, req: &Request, batch: Batch, staged: Ledger, version: &str) -> R<Reply> {
        if identity(&self.file)? != self.identity {
            return Err((18, 0));
        }
        self.uncertain = true;
        let (new, rows) = match batch.commit(&mut self.store, version, req) {
            Err((19, i)) => {
                self.uncertain = false;
                return Err((19, i));
            }
            result => result?,
        };
        if !batch.preview.is_empty() && batch.preview != rows {
            return Err((21, 0));
        }
        let next = revision(&new).map_err(|_| (21, 0))?;
        self.scope.remaining -= batch.debit;
        self.scope.writes -= batch.count;
        self.staged = Some((next, staged));
        self.uncertain = false;
        Ok(self.response(req.mode, next, batch.debit, batch.count, rows))
    }
}

#[cfg(test)]
mod tests;
