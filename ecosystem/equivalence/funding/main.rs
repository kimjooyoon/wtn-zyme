mod codec;
mod stream;
mod files {
    include!("../projection/files.rs");
    impl Scope {
        pub fn source(&self) -> &File {
            &self.deals
        }
    }
}
mod pages {
    include!("../settlement/chunks.rs");
}
mod rank;
mod walk;

use rank::Cursor;
use serde_json::{Value, json};
use std::{
    env,
    io::{self, BufRead, Write},
    process::ExitCode,
};
use wtn_zyme::{Fault, compile};

const PAGE: usize = 50;
const SPEC: &[u8] = include_bytes!("protocol.json");
const MATURITY: &[u8] = include_bytes!("maturity.json");
type R<T> = Result<T, Fault>;

enum Target {
    Stream,
    Live { data: Vec<u8>, pages: Vec<Value> },
    Rank(Box<rank::Index>),
    Selected(Value),
}

struct Output<'a> {
    writer: &'a mut dyn Write,
    target: Target,
    buffer: Vec<u8>,
    count: u64,
    length: usize,
}

impl<'a> Output<'a> {
    fn new(writer: &'a mut dyn Write, target: Target) -> Self {
        Self {
            writer,
            target,
            buffer: Vec::new(),
            count: 0,
            length: 0,
        }
    }
    fn send(&mut self, op: u8, row: &impl serde::Serialize) -> R<()> {
        self.send_at(op, row, || Cursor::Single)
    }
    fn send_at(
        &mut self,
        op: u8,
        row: &impl serde::Serialize,
        cursor: impl FnOnce() -> Cursor,
    ) -> R<()> {
        let bytes = &mut self.buffer;
        bytes.clear();
        serde_json::to_writer(&mut *bytes, row).map_err(|_| (27, 0))?;
        bytes.push(b'\n');
        let total = self.length + bytes.len();
        if total > codec::MAX || self.count >= 4096 {
            return Err((4, self.count as usize));
        }
        match &mut self.target {
            Target::Live { data, pages } => {
                if total > 1 << 22 {
                    return Err((4, self.count as usize));
                }
                pages.push(json!([
                    self.count,
                    op,
                    self.length,
                    bytes.len(),
                    deals::hash(bytes)
                ]));
                data.extend_from_slice(bytes);
            }
            Target::Rank(index) => index.record(cursor(), op, self.length, bytes),
            Target::Stream => self
                .writer
                .write_all(bytes)
                .map_err(|_| (21, self.count as usize))?,
            Target::Selected(_) => return Err((31, self.count as usize)),
        }
        self.length = total;
        self.count += 1;
        Ok(())
    }
    fn select(&mut self, render: impl FnOnce(&Cursor, &mut Vec<u8>) -> R<()>) -> R<()> {
        self.target = match std::mem::replace(&mut self.target, Target::Stream) {
            Target::Rank(index) => {
                Target::Selected(index.select(self.length, &mut self.buffer, render)?)
            }
            other => other,
        };
        Ok(())
    }
    fn finish(mut self, input: &mut impl BufRead) -> R<()> {
        let mut records = Vec::new();
        match self.target {
            Target::Live { data, pages } => {
                pages::hold(
                    &mut records,
                    &json!([self.count, data.len(), deals::hash(&data)]),
                )
                .map_err(|_| (4, 0))?;
                records.push(pages.into());
                records.push(pages::Record::bytes(data, 1024));
            }
            Target::Selected(header) => {
                pages::hold(&mut records, &header).map_err(|_| (4, 0))?;
                records.push(pages::Record::pieces::<{ rank::CHUNK }>(
                    self.buffer,
                    rank::CHUNK,
                ));
            }
            Target::Rank(_) => return Err((31, 0)),
            Target::Stream => {}
        }
        if !records.is_empty() {
            pages::choose(input, &mut self.writer, records).map_err(|_| (27, 0))?;
        }
        self.writer.flush().map_err(|_| (21, 0))
    }
}

fn execute(input: &mut impl BufRead, out: &mut impl Write, live: bool) -> R<ExitCode> {
    let mut head = [0; 4];
    input.read_exact(&mut head).map_err(|_| (27, 0))?;
    let len = u32::from_le_bytes(head) as usize;
    if len + 4 > codec::LIMIT {
        return Err((4, 0));
    }
    let mut buf = vec![0; len];
    input.read_exact(&mut buf).map_err(|_| (27, 0))?;
    if !live && !input.fill_buf().map_err(|_| (27, 0))?.is_empty() {
        return Err((27, 0));
    }
    let q = codec::decode(&buf)?;
    let target = match (live, q.rank) {
        (false, Some(_)) => return Err((26, 0)),
        (true, Some(ratio)) => Target::Rank(Box::new(rank::Index::new(ratio))),
        (true, None) => Target::Live {
            data: Vec::new(),
            pages: Vec::new(),
        },
        (false, None) => Target::Stream,
    };
    let mut spec: Value = serde_json::from_slice(SPEC).map_err(|_| (27, 0))?;
    let codes: [Vec<u8>; 2] = serde_json::from_value(spec["code"].take()).map_err(|_| (27, 0))?;
    let accounting = compile(&codes[0])?;
    let navigation = compile(&codes[1])?;
    let mut book = accounting.kernel()?;
    let mut steer = navigation.kernel()?;
    let mut output = Output::new(out, target);
    {
        let mut scope = files::Scope::load()?;
        let mut state = scope.project(&q, &mut book)?;
        if let Some(s) = state.as_mut().filter(|s| s.has_post()) {
            if q.extended || q.mode == 0 {
                let mut schedule: Value = serde_json::from_slice(MATURITY).map_err(|_| (27, 0))?;
                if schedule["base"][1] != deals::hash(SPEC) {
                    return Err((31, 0));
                }
                let code: Vec<u8> =
                    serde_json::from_value(schedule["code"].take()).map_err(|_| (27, 0))?;
                let policy = compile(&code)?;
                let mut rights = policy.kernel()?;
                if s.post(scope.source(), &mut book, &mut rights).is_none() {
                    state = None;
                }
            } else {
                state = None;
            }
        }
        let state = state.and_then(stream::State::finish);
        let mut store;
        let view = match &state {
            Some(s) => walk::View::Sparse(s, scope.source()),
            None if q.mode == 1 => return Err((26, 0)),
            None => {
                store = lines::Store::<deals::Ledger>::with_keys("market.deals", "keys".into());
                let (ledger, pin) = match store.read_versioned() {
                    Ok(data) => data,
                    Err(failure) => {
                        output.send(q.op, &lines::fault(&failure))?;
                        drop(store);
                        drop(scope);
                        output.select(|_, _| Err((31, 0)))?;
                        output.finish(input)?;
                        return Ok(ExitCode::FAILURE);
                    }
                };
                if pin != q.deals {
                    return Err((31, 0));
                }
                walk::View::Full(ledger)
            }
        };
        walk::Scan {
            q: &q,
            book: &mut book,
            steer: &mut steer,
            output: &mut output,
        }
        .run(&view)?;
        output.select(|cursor, bytes| {
            let query = cursor.query(&q)?;
            let mut page = Output::new(bytes, Target::Stream);
            walk::Scan {
                q: &query,
                book: &mut book,
                steer: &mut steer,
                output: &mut page,
            }
            .run(&view)?;
            if page.count != 1 {
                return Err((31, 0));
            }
            Ok(())
        })?;
    }
    output.finish(input)?;
    Ok(ExitCode::SUCCESS)
}

fn main() -> ExitCode {
    let args = env::args().skip(1).collect::<Vec<_>>();
    if args == ["52"] {
        return pages::serve();
    }
    let live = args == ["3", "52"];
    if !live && args != ["3"] {
        return ExitCode::from(12);
    }
    let mut out = io::BufWriter::new(io::stdout().lock());
    match execute(&mut io::stdin().lock(), &mut out, live) {
        Ok(status) => status,
        Err((e, i)) => {
            eprintln!("[-1,{e},{i}]");
            ExitCode::FAILURE
        }
    }
}
