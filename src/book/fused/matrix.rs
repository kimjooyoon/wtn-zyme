use super::{R, Value, events, json, phase};
use phase::matrix::Matrix;

pub const OP: u8 = 136;
pub const PREPARE: u8 = 137;
pub const MAX_FRAME: usize = 4 + phase::matrix::MAX_DIR + events::MAX_BYTES;

pub type Commit<'a> = events::Batch<'a, Matrix<'a>>;

impl<'a> Commit<'a> {
    pub fn open_matrix(
        frame: &'a [u8],
        pin: &[u8; 32],
        tag: &[u8; 32],
        approved: &[u8; 32],
    ) -> R<Self> {
        Self::parse(frame, pin, tag, approved, OP, MAX_FRAME, |dir| {
            Ok((Matrix::embedded(dir, *pin)?, 1))
        })
    }
}

pub fn project(
    view: &Matrix<'_>,
    revision: [u8; 32],
    day: u64,
    lookup: impl FnMut(u16) -> Option<&'static str>,
) -> R<Vec<u8>> {
    view.poststate(revision, day, lookup)
}

pub(super) fn prepare(args: &[Value]) -> R<Value> {
    let [_, pin, key, src, params, spec, offset, digest, cap] = args else {
        return Err((27, 1));
    };
    let start = offset.as_u64().ok_or((27, 7))?;
    let approved = super::post::revision(digest)?;
    let limit = cap.as_u64().ok_or((27, 9))?;
    let draft = events::compile(pin, key, src, params, events::Selector::Matrix, spec)?;
    let read = draft.resume(start, &approved, limit)?;
    if read[3][4].is_null() {
        return Err((4, 9));
    }
    Ok(json!([64, PREPARE, draft.header(), read, false]))
}

pub(crate) fn templates() -> impl Iterator<Item = Value> {
    let quote = json!([64,OP,{"1":[0]},{"1":[1]},{"1":[2]},{"1":[3]},{"1":[4]},0]);
    [
        json!(["commit_matrix",["pre_revision","key45","src2","params","matrix"],
            [1,5,[quote],[{"0":[0]}]]]),
        json!(["matrix_prepare",["pre_revision","key45","src2","params","matrix","before_B","approved_sha256","recovery_hex_B"],
            [1,8,[[64,PREPARE,{"1":[0]},{"1":[1]},{"1":[2]},{"1":[3]},{"1":[4]},{"1":[5]},{"1":[6]},{"1":[7]}]],[{"0":[0]}]]])
    ].into_iter()
}
