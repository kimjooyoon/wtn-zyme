use super::{Digest, R, Route, Value, post, windows};
use crate::book::phase::{batch::runs, sweep};

fn same_windows(tape: runs::Tape<'_>, map: &[u8], pin: &Digest) -> bool {
    if map.first() == Some(&127) {
        return tape.matches(&map[34..]);
    }
    if map.first() != Some(&126) || map.len() != sweep::FRAME {
        return false;
    }
    let field = |i| u16::from_le_bytes([map[i], map[i + 1]]);
    let first = i64::from(field(34));
    let width = field(36);
    let step = i64::from(i32::from_le_bytes(map[38..42].try_into().unwrap()));
    let mut seen = 0i64;
    let mut offset = 0;
    let mut exact = true;
    tape.original(pin, |chunk| {
        if offset == 34 {
            exact &= chunk == &map[44..];
        } else if offset >= 38 {
            let (pairs, tail) = chunk.as_chunks::<4>();
            exact &= tail.is_empty();
            for &[a, b, c, d] in pairs {
                exact &= i64::from(u16::from_le_bytes([a, b])) == first + step * seen
                    && u16::from_le_bytes([c, d]) == width;
                seen += 1;
            }
        }
        offset += chunk.len();
    });
    exact && seen == i64::from(field(42))
}

pub(super) fn route(
    pin: &Digest,
    frame: &[u8],
    batch: &windows::Commit<'_>,
    ranges: &Value,
) -> R<(Route, Vec<u8>)> {
    let tokens = runs::directory(ranges)?;
    let tape = runs::Tape::program(&tokens)?;
    let statements = batch.statements.as_bytes();
    let map = &frame[4..frame.len() - statements.len()];
    if !same_windows(tape, map, pin) {
        return Err((31, 2));
    }
    let alt = windows::View::Batch(tape.batch(*pin)?);
    if alt.bounds() != batch.reads.bounds()
        || alt.view_bound() != batch.reads.view_bound()
        || alt.shape() != batch.reads.shape()
    {
        return Err((31, 2));
    }
    let op = windows::PROGRAM;
    let [lo, hi] = u16::try_from(tokens.len())
        .map_err(|_| (4, 2))?
        .to_le_bytes();
    let mut binding = post::Binding::new(op, pin, &[op, 1, lo, hi]);
    binding.extend(&tokens);
    binding.extend(statements);
    Ok((
        Route {
            op,
            tag: binding.finish(),
            bytes: 4 + tokens.len() + statements.len(),
        },
        tokens,
    ))
}
