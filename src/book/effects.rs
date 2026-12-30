use super::{
    R, Value, fused,
    fused::{events, matrix, snapshot, windows},
    json,
    phase::sweep,
    post,
};
mod compact;
pub mod forecast;
pub mod stage;

pub const OP: u8 = 147;
type Digest = [u8; 32];
const CEILINGS: [u64; 8] = [
    (1 << 19) - 1,
    events::MAX_ROWS as u64,
    events::MAX_BYTES as u64,
    31,
    u16::MAX as u64,
    u16::MAX as u64,
    sweep::MAX_READS as u64,
    windows::MAX_VIEW as u64,
];
const ABSENT: u16 = 1 << 11;

struct Route {
    op: u8,
    tag: Digest,
    bytes: usize,
}

type Alternative = (Route, Vec<u8>);

struct Proposal {
    draft: fused::Prepared,
    approved: Digest,
    limits: Effects,
    base: Route,
    alt: Option<Alternative>,
}

struct Review {
    choice: Option<u8>,
    masks: [Option<u16>; 2],
}

struct Effects {
    limits: [u64; 8],
    width: usize,
}

impl Effects {
    fn inspect<T>(
        batch: &events::Batch<'_, T>,
        [lo, hi]: [u16; 2],
        extra: Option<[usize; 2]>,
    ) -> Self {
        let [positions, view] = extra.unwrap_or_default();
        Self {
            limits: [
                batch.verbs,
                batch.count as u64,
                batch.statements.len() as u64,
                u64::from(batch.required_reads()),
                u64::from(lo),
                u64::from(hi),
                positions as u64,
                view as u64,
            ],
            width: if extra.is_none() { 6 } else { 8 },
        }
    }

    fn terms(&self) -> &[u64] {
        &self.limits[..self.width]
    }

    fn denied(&self, row: &[Value], binding: [&Digest; 3]) -> R<u16> {
        if row.len() != 4 + self.width {
            return Err((27, 4));
        }
        let mut denied = 0u16;
        for (i, digest) in binding.into_iter().enumerate() {
            if &post::revision(&row[1 + i])? != digest {
                denied |= 1 << i;
            }
        }
        let mut low = 0;
        for (i, (&need, cap)) in self.terms().iter().zip(&row[4..]).enumerate() {
            let cap = cap.as_u64().ok_or((27, 4))?;
            if cap > CEILINGS[i] || cap == 0 && i != 4 && i != 5 {
                return Err((18, 4));
            }
            if i == 4 {
                low = cap;
            } else if i == 5 && low > cap {
                return Err((18, 4));
            }
            if match i {
                0 | 3 => need & !cap != 0,
                4 => cap > need,
                _ => cap < need,
            } {
                denied |= 1 << (3 + i);
            }
        }
        Ok(denied)
    }
}

impl Proposal {
    fn routes(&self) -> impl Iterator<Item = &Route> {
        std::iter::once(&self.base).chain(self.alt.iter().map(|(r, _)| r))
    }

    fn review(&self, grants: &Value) -> R<Review> {
        let (_, pin, _) = self.draft.review_parts();
        let mut masks = [None; 2];
        if !grants.is_null() {
            let rows = grants
                .as_array()
                .filter(|a| a.len() <= self.routes().count())
                .ok_or((27, 4))?;
            masks.fill(Some(ABSENT));
            for row in rows {
                let row = row.as_array().ok_or((27, 4))?;
                let (i, route) = self
                    .routes()
                    .enumerate()
                    .find(|(_, r)| row.first().is_some_and(|op| op == r.op))
                    .ok_or((27, 4))?;
                if masks[i] != Some(ABSENT) {
                    return Err((27, 4));
                }
                masks[i] = Some(self.limits.denied(row, [pin, &route.tag, &self.approved])?);
            }
        }
        let choice = self
            .routes()
            .zip(masks)
            .filter(|(_, d)| *d == Some(0))
            .min_by_key(|(r, _)| (r.bytes, r.op))
            .map(|(r, _)| r.op);
        Ok(Review { choice, masks })
    }

    fn quote(&self, grants: &Value) -> R<Value> {
        let review = self.review(grants)?;
        let rows: Vec<_> = self
            .routes()
            .zip(review.masks)
            .map(|(r, d)| json!([r.op, hex::encode(r.tag), r.bytes, d]))
            .collect();
        Ok(json!([
            64,
            OP,
            review.choice,
            self.limits.terms(),
            rows,
            false
        ]))
    }
}

fn inspect(
    bytes: &[u8],
    pin: &Digest,
    tag: &Digest,
    approved: &Digest,
    ranges: &Value,
) -> R<(Effects, Option<Alternative>)> {
    let effects = match bytes[0] {
        events::OP => {
            let b = events::Batch::open(bytes, pin, tag, approved)?;
            Effects::inspect(&b, b.reads.bounds(), None)
        }
        matrix::OP => {
            let b = matrix::Commit::open_matrix(bytes, pin, tag, approved)?;
            Effects::inspect(
                &b,
                b.reads.bounds(),
                Some([b.reads.positions(), b.reads.limit()]),
            )
        }
        snapshot::OP => {
            let b = snapshot::Commit::open_snapshot(bytes, pin, tag, approved)?;
            Effects::inspect(
                &b,
                b.reads.bounds(),
                Some([b.reads.reads(), b.reads.view_bound()]),
            )
        }
        windows::OP | windows::PROGRAM => {
            let compact = bytes[0] == windows::OP;
            let b = if compact {
                windows::Commit::open_windows(bytes, pin, tag, approved)?
            } else {
                windows::Commit::open_program(bytes, pin, tag, approved)?
            };
            let need = Effects::inspect(
                &b,
                b.reads.bounds(),
                Some([b.reads.positions(), b.reads.view_bound()]),
            );
            let alt = if compact {
                Some(compact::route(pin, bytes, &b, ranges)?)
            } else {
                None
            };
            return Ok((need, alt));
        }
        _ => return Err((27, 2)),
    };
    Ok((effects, None))
}

pub(super) fn compile(args: &[Value], bank: &crate::library::Bank) -> R<Value> {
    let [request, approved, grants] = args else {
        return Err((27, 1));
    };
    prepare(request, approved, bank)?.quote(grants)
}

fn prepare(request: &Value, approved: &Value, bank: &crate::library::Bank) -> R<Proposal> {
    let parts = request.as_array().ok_or((27, 2))?;
    let [family, mode, _, _, _, _, ranges, .., limit] = parts.as_slice() else {
        return Err((27, 2));
    };
    if family != 64 || limit != 0 || !matches!(mode.as_u64(), Some(114 | 128 | 131 | 136 | 142)) {
        return Err((27, 2));
    }
    let approved = post::revision(approved)?;
    let draft = fused::prepare(&parts[1..parts.len() - 1], bank)?;
    let (bytes, pin, tag) = draft.review_parts();
    let (limits, alt) = inspect(bytes, pin, tag, &approved, ranges)?;
    let base = Route {
        op: bytes[0],
        tag: *tag,
        bytes: bytes.len(),
    };
    Ok(Proposal {
        draft,
        approved,
        limits,
        base,
        alt,
    })
}

pub(crate) fn template() -> Value {
    json!(["commit_effects",["request64_cap0","approved_events_sha256","grants_or_null"],
        [1,3,[[64,OP,{"1":[0]},{"1":[1]},{"1":[2]}]],[{"0":[0]}]]])
}
