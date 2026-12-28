use super::{
    R, events,
    phase::{batch, sweep},
};

pub const OP: u8 = 128;
pub const PROGRAM: u8 = 131;
pub const PROGRAM_LIMIT: usize = 4 + 4 * sweep::MAX_ROWS + events::MAX_BYTES;
pub const MAX_FRAME: usize = 4 + batch::MAX_FRAME + events::MAX_BYTES;
pub const MAX_VIEW: usize = batch::ROW_BYTES * sweep::MAX_ROWS;
pub type Commit<'a> = events::Batch<'a, View<'a>>;

pub enum View<'a> {
    Sweep(sweep::Sweep),
    Batch(batch::Batch<'a>),
}

impl<'a> View<'a> {
    pub(super) fn open(map: &'a [u8], pin: &[u8; 32]) -> R<Self> {
        let (view, revision, limit) = match map.first() {
            Some(126) => {
                let s = sweep::Sweep::open(map, &sweep::seal(map))?;
                let (rev, limit) = (s.revision(), s.limit());
                (Self::Sweep(s), rev, limit)
            }
            Some(127) => {
                let b = batch::Batch::open(map, &batch::seal(map))?;
                let (rev, limit) = (b.revision(), b.limit());
                (Self::Batch(b), rev, limit)
            }
            _ => return Err((27, 0)),
        };
        if revision != *pin || limit != view.view_bound() {
            return Err((31, 0));
        }
        Ok(view)
    }
    pub fn rows(&self) -> usize {
        match self {
            Self::Sweep(s) => s.rows(),
            Self::Batch(b) => b.rows(),
        }
    }
    pub fn positions(&self) -> usize {
        match self {
            Self::Sweep(s) => s.positions(),
            Self::Batch(b) => b.positions(),
        }
    }
    pub fn view_bound(&self) -> usize {
        self.rows() * batch::ROW_BYTES
    }
    pub fn bounds(&self) -> [u16; 2] {
        match self {
            Self::Sweep(s) => s.bounds(),
            Self::Batch(b) => b.bounds(),
        }
    }
    pub fn shape(&self) -> [usize; 2] {
        match self {
            Self::Sweep(s) => [s.positions(), s.lookups(s.cost())],
            Self::Batch(b) => [b.positions(), b.cost()[3]],
        }
    }
    pub fn snapshot(
        &self,
        day: u64,
        lookup: impl FnMut(u16) -> Option<&'static str>,
    ) -> R<Vec<u8>> {
        match self {
            Self::Sweep(s) => s.snapshot(day, lookup),
            Self::Batch(b) => b.snapshot(day, lookup),
        }
    }
}

impl<'a> Commit<'a> {
    pub fn open_program(
        frame: &'a [u8],
        pin: &[u8; 32],
        tag: &[u8; 32],
        approved: &[u8; 32],
    ) -> R<Self> {
        Self::parse(
            frame,
            pin,
            tag,
            approved,
            PROGRAM,
            PROGRAM_LIMIT,
            |tokens| {
                let batch = batch::runs::Tape::program(tokens)?.batch(*pin)?;
                Ok((View::Batch(batch), 1))
            },
        )
    }
    pub fn open_windows(
        frame: &'a [u8],
        pin: &[u8; 32],
        tag: &[u8; 32],
        approved: &[u8; 32],
    ) -> R<Self> {
        Self::parse(frame, pin, tag, approved, OP, MAX_FRAME, |map| {
            Ok((View::open(map, pin)?, 1))
        })
    }
}
