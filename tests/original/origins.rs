use super::independent;
use wtn_zyme::{floor::Trace, origins::Matches};

#[derive(Clone, Copy)]
pub struct History {
    pub codes: [u8; 64],
    end: Option<u8>,
    loss: Option<[u8; 3]>,
}

impl History {
    pub fn new(trace: &Trace, seed: usize) -> Self {
        let mut codes = [0; 64];
        match independent::walk(trace, seed as u64, &mut codes) {
            Ok((end, loss)) => Self {
                codes,
                end: end.map(|n| n as u8),
                loss: loss.map(|a| a.map(|v| v as u8)),
            },
            Err((27, i)) if trace.events()[i][2] == 1 => Self {
                codes,
                end: None,
                loss: None,
            },
            Err(e) => panic!("{e:?}"),
        }
    }
}

pub fn enumerate(rows: impl Iterator<Item = History>, observed: &[u8]) -> Matches {
    let mut found = Matches::default();
    let mut furthest = 0;
    for (id, row) in rows.enumerate() {
        if let Some(i) = observed
            .iter()
            .zip(&row.codes)
            .position(|(&q, &c)| c == 0 || (q != b'.' && c != q))
        {
            furthest = furthest.max(i);
        } else {
            found.starts |= 1u128 << id;
            if let Some(end) = row.end {
                found.ends |= 1u128 << end;
            } else {
                assert!(row.loss.is_some());
                if let Some(prior) = found.unknown {
                    assert_eq!(Some(prior), row.loss);
                }
                found.unknown = row.loss;
            }
        }
    }
    if found.starts == 0 {
        found.first_empty = Some(furthest as u8);
    }
    found
}
