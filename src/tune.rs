use crate::{Op, R, build};

pub(crate) struct Candidate {
    pub src: Vec<u8>,
    pub score: u64,
    pub trials: usize,
}

pub(crate) fn check_policy(q: &[u8], at: usize) -> R<()> {
    if q.len() > 64
        || !q.len().is_multiple_of(2)
        || !q
            .as_chunks::<2>()
            .0
            .iter()
            .all(|p| p[0] >= 128 && (p[1] == 32 || (p[1] == 34 && p[0] > 128)))
    {
        return Err((16, at));
    }
    Ok(())
}

pub(crate) fn tune(target: u64, q: &[u8], fuel: &mut usize) -> R<Candidate> {
    check_policy(q, 0)?;
    let mut best = None;
    let (mut lo, mut hi) = (0, target);
    let mut trials = 0;
    while lo <= hi {
        let x = if trials == 0 {
            target
        } else {
            lo + (hi - lo) / 2
        };
        trials += 1;
        let mut src = Vec::with_capacity(10 + q.len());
        if x < 128 {
            src.push(128 + x as u8)
        } else {
            src.push(1);
            src.extend(x.to_le_bytes());
        }
        src.extend(q);
        src.push(48);
        *fuel = fuel.checked_sub(src.len()).ok_or((4, 0))?;
        let score = match build(&src, fuel) {
            Ok(p) => match p.graph.code.as_slice() {
                [Op(1, n, 0)] => Some(*n),
                _ => return Err((16, 0)),
            },
            Err((7, _)) => None,
            Err(e) => return Err(e),
        };
        if let Some(n) = score
            && n <= target
        {
            best = Some((src, n));
            if n == target {
                break;
            }
            lo = x + 1;
        } else {
            if x == 0 {
                break;
            }
            hi = x - 1;
        }
    }
    let (src, score) = best.ok_or((17, 0))?;
    Ok(Candidate { src, score, trials })
}
