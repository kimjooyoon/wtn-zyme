use super::{R, Value, events, json, phase, post};
use phase::source::{self, Literal};

pub mod stage;
pub const OP: u8 = 142;
pub const PREPARE: u8 = 143;
pub const MAX_FRAME: usize = 4 + source::MAX_FRAME + events::MAX_BYTES;
pub type Commit<'a> = events::Batch<'a, View<'a>>;

pub(super) fn payload(words: usize) -> R<usize> {
    if !(1..=(source::MAX_FRAME - phase::HEAD) / 2).contains(&words) {
        return Err((4, 0));
    }
    Ok(words * 2)
}
pub(super) fn directory(pin: &[u8; 32], text: &Value) -> R<Vec<u8>> {
    Ok(source::compile(pin, text.as_str().ok_or((27, 6))?.as_bytes())?.frame())
}

enum Code<'a> {
    Runs(phase::Plan<'a>),
    Literal(Literal<'a>),
}
pub struct View<'a> {
    code: Code<'a>,
    mask: u8,
}

pub(super) fn view_bound(mask: u8, reads: usize) -> usize {
    let rows = mask.count_ones() as usize;
    rows * phase::batch::ROW_BYTES + reads / rows * (mask & 6).count_ones() as usize
}

impl<'a> View<'a> {
    pub(super) fn open(raw: &'a [u8], pin: &[u8; 32]) -> R<Self> {
        let code = if raw.first() == Some(&source::LITERAL) {
            Code::Literal(Literal::embedded(raw, pin)?)
        } else {
            Code::Runs(phase::Plan::embedded(raw, pin)?)
        };
        Ok(Self { code, mask: raw[2] })
    }
    pub fn mask(&self) -> u8 {
        self.mask
    }
    pub fn bounds(&self) -> [u16; 2] {
        match &self.code {
            Code::Runs(p) => p.bounds(),
            Code::Literal(p) => p.bounds(),
        }
    }
    pub fn reads(&self) -> usize {
        match &self.code {
            Code::Runs(p) => p.shape()[0] * self.mask.count_ones() as usize,
            Code::Literal(p) => p.reads(),
        }
    }
    pub fn visits(&self) -> usize {
        match &self.code {
            Code::Runs(p) => p.shape()[1],
            Code::Literal(p) => p.reads() / self.mask.count_ones() as usize,
        }
    }
    pub fn view_bound(&self) -> usize {
        view_bound(self.mask, self.reads())
    }
    pub fn render(&self, day: u64, lookup: impl FnMut(u16) -> Option<&'static str>) -> R<Vec<u8>> {
        let out = match &self.code {
            Code::Runs(p) => p.render(day, lookup)?,
            Code::Literal(p) => p.render(day, lookup)?,
        };
        if out.len() > self.view_bound() {
            return Err((4, 0));
        }
        Ok(out)
    }
}

impl<'a> Commit<'a> {
    pub fn open_snapshot(
        frame: &'a [u8],
        pin: &[u8; 32],
        seal: &[u8; 32],
        approved: &[u8; 32],
    ) -> R<Self> {
        Self::parse(frame, pin, seal, approved, OP, MAX_FRAME, |map| {
            let view = View::open(map, pin)?;
            let mask = view.mask();
            Ok((view, mask))
        })
    }
}

fn lower(args: &[Value]) -> R<(super::Prepared, u64, [u8; 32], u64)> {
    let [_, pin, key, src, params, text, offset, digest, cap] = args else {
        return Err((27, 1));
    };
    let start = offset.as_u64().ok_or((27, 7))?;
    let approved = post::revision(digest)?;
    let limit = cap.as_u64().ok_or((27, 9))?;
    let draft = events::compile(pin, key, src, params, events::Selector::Snapshot, text)?;
    Ok((draft, start, approved, limit))
}

pub(super) fn prepare(args: &[Value]) -> R<Value> {
    let (draft, start, approved, limit) = lower(args)?;
    let read = draft.resume(start, &approved, limit)?;
    Ok(json!([64, PREPARE, draft.header(), read, false]))
}
pub fn native(
    op: &str,
    release: &[String],
    input: impl std::io::Read,
    mut out: impl std::io::Write,
) -> R<()> {
    let max = crate::LIMIT + 1 + source::MAX_INPUT;
    let mut bytes = Vec::new();
    std::io::Read::read_to_end(&mut input.take((max + 1) as u64), &mut bytes)
        .map_err(|_| (11, 0))?;
    if bytes.len() > max {
        return Err((4, 0));
    }
    let at = bytes.iter().position(|b| *b == 10).unwrap_or(bytes.len());
    if at > crate::LIMIT {
        return Err((4, 0));
    }
    let mut request: Vec<Value> = serde_json::from_slice(&bytes[..at]).map_err(|_| (13, 0))?;
    let code = match op {
        "142" => OP,
        "143" => PREPARE,
        _ => return Err((12, 0)),
    };
    if request.len() < 8 || request[0] != 64 || request[1] != code {
        return Err((27, 1));
    }
    if request[6].is_null() {
        if at == bytes.len() {
            return Err((27, 6));
        }
        bytes.drain(..=at);
        request[6] = Value::String(String::from_utf8(bytes).map_err(|_| (27, 6))?);
    } else if bytes.len() > at + 1 {
        return Err((25, 0));
    }
    let args = &request[1..];
    if release.is_empty() && code == PREPARE {
        let receipt = prepare(args)?;
        return writeln!(out, "{receipt}").map_err(|_| (11, 0));
    }
    let [tag, cap] = release else {
        return Err((27, 2));
    };
    let grant = post::revision(&json!(tag))?;
    let limit = cap
        .parse::<usize>()
        .ok()
        .filter(|n| n.to_string() == *cap)
        .ok_or((27, 3))?;
    let frame = if code == OP {
        if request.len() != 8 || request[7] != 0 {
            return Err((27, 7));
        }
        events::compile(
            &request[2],
            &request[3],
            &request[4],
            &request[5],
            events::Selector::Snapshot,
            &request[6],
        )?
        .release(&grant, limit)?
    } else {
        let (draft, start, approved, hex) = lower(args)?;
        if hex != 0 {
            return Err((27, 9));
        }
        let (ticket, bytes) = draft.replay_bytes(start, &approved)?;
        if post::revision(&ticket[2])? != grant {
            return Err((31, 0));
        }
        if bytes.len() > limit {
            return Err((4, bytes.len()));
        }
        super::history::History::open(&bytes, &grant)?;
        bytes
    };
    out.write_all(&frame).map_err(|_| (11, 0))
}

pub(crate) fn templates() -> impl Iterator<Item = Value> {
    [
        json!(["commit_snapshot",["pre_revision","key45","src2","params","snapshot_lf"],
        [1,5,[[64,OP,{"1":[0]},{"1":[1]},{"1":[2]},{"1":[3]},{"1":[4]},0]],[{"0":[0]}]]]),
        json!(["snapshot_prepare",["pre_revision","key45","src2","params","snapshot_lf","before_B","approved_sha256","recovery_hex_B"],
        [1,8,[[64,PREPARE,{"1":[0]},{"1":[1]},{"1":[2]},{"1":[3]},{"1":[4]},{"1":[5]},{"1":[6]},{"1":[7]}]],[{"0":[0]}]]])
    ].into_iter()
}
