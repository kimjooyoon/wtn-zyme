use wtn_zyme::{
    Fault,
    floor::{Trace, Transcript},
};

use super::reference;

pub fn execute(trace: &Trace) -> Result<Transcript, Fault> {
    let mut codes = [0; 64];
    let (stored, unknown) = walk(trace, trace.initial(), &mut codes)?;
    Ok((codes, stored, unknown))
}

type End = (Option<u64>, Option<[u64; 3]>);

#[inline]
pub fn walk(trace: &Trace, mut stored: u64, codes: &mut [u8; 64]) -> Result<End, Fault> {
    let points = trace.points();
    for (i, &[mode, target, lost]) in trace.events().iter().enumerate() {
        let [height, release, state, head, ..] = points[stored as usize];
        let [h, r, _, _, previous, prior, parent] = points[target as usize];
        let code = reference::status([
            mode,
            u64::from(stored != 0),
            u64::from(stored == target),
            u64::from(stored == previous),
            u64::from(state == prior),
            u64::from(head == parent),
            height,
            release,
            h,
            r,
        ]);
        let commits = match code {
            1..=4 | 6 => false,
            5 | 7 => true,
            _ => return Err((31, i)),
        };
        if lost == 1 {
            if !commits {
                return Err((27, i));
            }
            codes[i] = b'?';
            return Ok((None, Some([i as u64, stored, target])));
        }
        if commits {
            stored = target
        }
        codes[i] = b'0' + code as u8;
    }
    Ok((Some(stored), None))
}
