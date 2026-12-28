use super::{R, packet::Request};
use std::ops::RangeInclusive;
use wtn_zyme::book::Event;

pub struct Scope {
    mask: u64,
    actors: RangeInclusive<u64>,
    claims: RangeInclusive<u64>,
    recipients: RangeInclusive<u64>,
    step: u64,
    pub remaining: u64,
    pub writes: u64,
}

pub fn valid([op, who, arg, n]: Event, extended: bool) -> bool {
    if who > 65535 || arg > 65535 {
        return false;
    }
    match op {
        0 => arg == 0 && n == 0,
        1 | 6 => n == 0,
        2..=7 => wtn_zyme::book::post::valid([op, who, arg, n]),
        8 => extended && (8..=4_000_000_000).contains(&n),
        _ => false,
    }
}

impl Scope {
    pub fn read_range(words: &[String]) -> R<Self> {
        let mut scope = Self::parse("0", &[])?;
        scope.mask = 1;
        if !words.is_empty() {
            let [low, high] = words else {
                return Err((27, 2));
            };
            let id = |s: &str| s.parse::<u16>().map(u64::from).map_err(|_| (27, 2));
            scope.actors = id(low)?..=id(high)?;
            if scope.actors.is_empty() {
                return Err((18, 0));
            }
        }
        Ok(scope)
    }

    pub fn read_claims(words: &[String]) -> R<Self> {
        if words.len() != 2 {
            return Err((27, 2));
        }
        let mut view = Self::read_range(words)?;
        view.mask = 2;
        view.claims = view.actors;
        view.actors = 0..=0;
        Ok(view)
    }

    pub fn parse(mode: &str, words: &[String]) -> R<Self> {
        let [mask, a, b, c, d, e, f, remaining, step, writes]: [u64; 10] = match (mode, words) {
            ("0", []) => [3, 0, 65535, 0, 65535, 0, 65535, 0, 0, 0],
            ("3", args) if args.len() == 10 => {
                let mut out = [0; 10];
                for (i, v) in args.iter().enumerate() {
                    out[i] = v.parse().map_err(|_| (27, i + 2))?;
                }
                out
            }
            _ => return Err((27, 0)),
        };
        if mask > 511 || a > b || c > d || e > f || [b, d, f].iter().any(|&v| v > 65535) {
            return Err((18, 0));
        }
        Ok(Self {
            mask,
            actors: a..=b,
            claims: c..=d,
            recipients: e..=f,
            remaining,
            step,
            writes,
        })
    }

    pub fn permit_phases(&self, bounds: [u16; 2]) -> R<()> {
        for (i, id) in bounds.into_iter().enumerate() {
            if self.mask & (1 << 1) == 0 || !self.claims.contains(&u64::from(id)) {
                return Err((18, i));
            }
        }
        Ok(())
    }

    pub fn writable(&self) -> bool {
        self.mask & !3 != 0 && self.writes > 0
    }

    pub fn words(&self) -> wtn_zyme::book::program::Grant {
        [
            self.mask,
            *self.actors.start(),
            *self.actors.end(),
            *self.claims.start(),
            *self.claims.end(),
            *self.recipients.start(),
            *self.recipients.end(),
            self.remaining,
            self.step,
            self.writes,
        ]
    }

    pub fn authorize(&self, req: &Request) -> R<()> {
        for (i, &evt) in req.events.iter().enumerate() {
            if valid(evt, req.extended) {
                self.permit(evt, req.mode, i)?
            }
        }
        Ok(())
    }
    pub fn permit(&self, [op, who, arg, amount]: Event, mode: u8, i: usize) -> R<()> {
        if self.mask & (1 << op) == 0
            || !self.actors.contains(&who)
            || (mode == 0 && op > 1)
            || (matches!(op, 1 | 5 | 6 | 8) && !self.claims.contains(&arg))
            || (op == 7 && !self.recipients.contains(&arg))
            || amount > self.step
        {
            return Err((18, i));
        }
        Ok(())
    }
}
