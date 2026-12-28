use super::{Digest, Result, Sha256, io, meter};
use std::hint::black_box;
use wtn_zyme::book::phase::{PhaseBook, batch::runs};

type Labels = Vec<Option<&'static str>>;

fn labels(data: &[u8]) -> Result<(Labels, PhaseBook)> {
    let mut rows = std::str::from_utf8(data)?.lines();
    if rows.next() != Some("deposit a0 1000000") {
        return Err("cursor_fixture".into());
    }
    let mut labels = vec![None; 65536];
    let mut book = PhaseBook::default();
    let mut apply = |event| -> Result<()> {
        if book.apply(event).map_err(|_| "cursor_event")?[0] != 1 {
            return Err("cursor_denied".into());
        }
        Ok(())
    };
    apply([2, 0, 0, 1_000_000])?;
    for line in rows {
        let mut row = line.split_ascii_whitespace();
        let op = row.next();
        let id = row
            .next()
            .and_then(|s| s.strip_prefix('c'))
            .ok_or("cursor_claim")?
            .parse::<u16>()?;
        let label = &mut labels[usize::from(id)];
        if row.next() != Some("a0") {
            return Err("cursor_owner".into());
        }
        *label = match (op, *label, row.next(), row.next()) {
            (Some("offer"), None, Some("20"), None) => {
                apply([5, 0, id.into(), 20])?;
                Some("offered")
            }
            (Some("cancel"), Some("offered"), None, None) => {
                apply([6, 0, id.into(), 0])?;
                Some("cancelled")
            }
            _ => return Err("cursor_transition".into()),
        };
    }
    Ok((labels, book))
}

fn sample(
    frame: &[u8],
    tag: &[u8; 32],
    labels: &Labels,
    book: Option<&PhaseBook>,
    direct: bool,
) -> Result<([usize; 3], Vec<u8>)> {
    let base = meter::reset();
    let mut buf = Vec::new();
    let p = if direct {
        runs::direct(black_box(frame), tag)
    } else {
        runs::open(black_box(frame), tag, &mut buf)
    }
    .map_err(|_| "cursor_frame")?;
    let plan = meter::peak(base);
    let output = match book {
        Some(b) => p.indexed(b),
        None => p.snapshot(0, |id| labels[usize::from(id)]),
    }
    .map_err(|_| "cursor_eval")?;
    black_box(&p);
    let total = meter::peak(base);
    drop(p);
    drop(buf);
    if meter::reset() != base + output.capacity() {
        return Err("cursor_leak".into());
    }
    Ok(([plan, total, output.capacity()], output))
}

pub(super) fn compare(input: &[u8]) -> Result<()> {
    let (head, body) = input.split_at_checked(2).ok_or("cursor_head")?;
    let (frame, data) = body
        .split_at_checked(u16::from_le_bytes(head.try_into()?) as usize)
        .ok_or("cursor_input")?;
    let pin = Sha256::digest(data);
    if frame.get(2..34) != Some(pin.as_slice()) {
        return Err("cursor_pin".into());
    }
    let (labels, book) = labels(data)?;
    let tag = runs::seal(frame);
    let run = |direct| -> Result<([usize; 4], Vec<u8>)> {
        let ([plan, full, capacity], out) = sample(frame, &tag, &labels, None, direct)?;
        let ([shared, indexed, bytes], other) = sample(frame, &tag, &labels, Some(&book), direct)?;
        if (plan, capacity) != (shared, bytes) || out != other {
            return Err("cursor_index".into());
        }
        Ok(([plan, full, indexed, capacity], out))
    };
    let a = run(false)?;
    let b = run(true)?;
    if a.1 != b.1 || run(true)? != b || run(false)? != a {
        return Err("cursor_repeat".into());
    }
    let row = (
        hex::encode(tag),
        hex::encode(pin),
        hex::encode(Sha256::digest(&a.1)),
        a.1.len(),
        a.0,
        b.0,
    );
    serde_json::to_writer(io::stdout().lock(), &row)?;
    Ok(())
}
