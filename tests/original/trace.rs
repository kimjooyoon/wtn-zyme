use wtn_zyme::{
    Fault,
    floor::{Trace, Transcript},
};

use super::reference;

pub fn execute(trace: &Trace) -> Result<Transcript, Fault> {
    let mut stored = trace.initial();
    let points = trace.points();
    let mut codes = [0; 64];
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
            return Ok((codes, None, Some([i as u64, stored, target])));
        }
        if commits {
            stored = target
        }
        codes[i] = b'0' + code as u8;
    }
    Ok((codes, Some(stored), None))
}
