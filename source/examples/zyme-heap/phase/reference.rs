use serde_json::{Value, json};
use std::collections::BTreeMap;
use wtn_zyme::book::phase::Plan;
type R<T> = Result<T, (u8, usize)>;
pub(super) fn original<'label>(
    plan: &Plan<'_>,
    mask: u8,
    day: u64,
    mut read: impl FnMut(u16) -> Option<&'label str>,
) -> R<Vec<u8>> {
    let [positions, _] = plan.shape();
    let mut labels = Vec::with_capacity(12);
    let mut counts = [0usize; 12];
    let mut codes = String::with_capacity(if mask & 6 != 0 { positions } else { 0 });
    let mut groups = 0;
    let mut previous = None;
    for (id, n) in plan.segments() {
        let label = read(id);
        let i = match labels.iter().position(|&x| x == label) {
            Some(i) => i,
            None if labels.len() < 12 => {
                labels.push(label);
                labels.len() - 1
            }
            _ => return Err((31, 0)),
        };
        counts[i] += n;
        if mask & 6 != 0 {
            groups += usize::from(previous != Some(i));
            previous = Some(i);
            codes.extend(std::iter::repeat_n(char::from(b'A' + i as u8), n));
        }
    }
    let mut out = Vec::new();
    fn emit(out: &mut Vec<u8>, row: Value) -> R<()> {
        serde_json::to_writer(&mut *out, &row).map_err(|_| (11, 0))?;
        out.push(10);
        Ok(())
    }
    if mask & 1 != 0 {
        let totals: BTreeMap<_, _> = labels
            .iter()
            .map(|x| x.unwrap_or("missing"))
            .zip(counts)
            .collect();
        emit(&mut out, json!({"day":day,"counts":totals}))?;
    }
    if mask & 6 != 0 {
        let legend: BTreeMap<_, _> = ('A'..='L').zip(labels).collect();
        let compact = mask & 4 != 0 && 10 + 7 * groups < positions;
        if mask & 2 != 0 || !compact {
            let first = out.len();
            emit(&mut out, json!({"day":day,"legend":legend,"codes":codes}))?;
            if mask & 6 == 6 && !compact {
                out.extend_from_within(first..);
            }
        }
        if compact {
            let mut ends = Vec::with_capacity(groups);
            let mut short = String::with_capacity(groups);
            let mut end = 0;
            for run in codes.as_bytes().chunk_by(|x, y| x == y) {
                end += run.len();
                short.push(char::from(run[0]));
                ends.push(end as u16);
            }
            emit(
                &mut out,
                json!({"codes":short,"day":day,"ends":ends,"legend":legend}),
            )?;
        }
    }
    Ok(out)
}
