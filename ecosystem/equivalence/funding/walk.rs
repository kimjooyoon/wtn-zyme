use crate::{
    Cursor, Output, PAGE, R,
    codec::Program,
    stream::{Entry, State},
};
use deals::{Fund, Ledger};
use lines::Name;
use serde::Serialize;
use serde_json::json;
use std::{fs::File, ops::Bound};
use wtn_zyme::Kernel;

pub enum View<'a> {
    Sparse(&'a State, &'a File),
    Full(&'a Ledger),
}

struct Terms {
    name: Name,
    fund: Fund,
    orders: u64,
    counted: u64,
    today: u64,
}

#[derive(Serialize)]
struct Reserved<'a> {
    by: &'a str,
    day: u64,
    request: &'a str,
}

#[derive(Serialize)]
struct Order {
    amount: u64,
    counted: u64,
    earned: u64,
    free: u64,
    offer: Name,
    payer: Name,
    phase: &'static str,
}

#[derive(Serialize)]
struct Header<'a> {
    closes: u64,
    counted: u64,
    due: u64,
    r#for: Option<&'a str>,
    fund: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    more: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    offers: Option<&'a [Order]>,
    orders: u64,
    proof: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    reserved: Option<Reserved<'a>>,
    state: &'static str,
    target: u64,
    today: u64,
}

#[derive(Serialize)]
#[serde(untagged)]
enum Listing<'a> {
    Fund(Header<'a>),
    Next { more: String },
}

impl Terms {
    fn header<'a>(&'a self, more: Option<String>, offers: Option<&'a [Order]>) -> Header<'a> {
        let f = &self.fund;
        Header {
            closes: f.closes,
            counted: self.counted,
            due: f.due,
            r#for: (!f.by.is_empty()).then_some(&f.by),
            fund: &self.name,
            more,
            offers,
            orders: self.orders,
            proof: &f.proof,
            reserved: f.right.as_ref().map(|right| Reserved {
                by: &right.maker,
                day: right.day,
                request: &right.request,
            }),
            state: f.state(self.today),
            target: f.target,
            today: self.today,
        }
    }
}

impl View<'_> {
    fn live<'a>(&'a self, from: &'a str) -> Box<dyn Iterator<Item = (Name, Name)> + 'a> {
        match self {
            Self::Sparse(state, _) => Box::new(
                state
                    .active
                    .range::<str, _>((Bound::Included(from), Bound::Unbounded))
                    .map(|(p, k)| (p.clone(), k.clone())),
            ),
            Self::Full(ledger) => Box::new(ledger.live_funds(from)),
        }
    }
    fn terms(&self, name: Name) -> Option<Terms> {
        match self {
            Self::Sparse(state, _) => {
                let g = state.groups.get(&name)?;
                Some(Terms {
                    name,
                    fund: g.fund.clone(),
                    orders: g.orders,
                    counted: g.counted,
                    today: state.day,
                })
            }
            Self::Full(ledger) => {
                let fund = ledger.fund(&name)?;
                let (orders, counted) = match &fund.right {
                    None => ledger.raised(&name),
                    Some(r) => (r.orders, r.counted),
                };
                Some(Terms {
                    name,
                    fund,
                    orders,
                    counted,
                    today: ledger.day,
                })
            }
        }
    }
    fn entries<'a>(
        &'a self,
        name: &'a str,
        from: &'a str,
    ) -> R<Box<dyn Iterator<Item = R<Entry>> + 'a>> {
        Ok(match self {
            Self::Sparse(s, file) => s.entries(file, name, from)?,
            Self::Full(d) => Box::new(d.fund_orders(name, from).map(|(id, claim)| {
                let phase = claim.phase_name();
                Ok(Entry {
                    id,
                    payer: claim.payer,
                    amount: claim.amount,
                    free: claim.reward.free,
                    earned: claim.reward.earned,
                    phase,
                })
            })),
        })
    }
}

struct Credits<'a, 'k> {
    kernel: &'a mut Kernel<'k>,
    table: [Option<(u64, u64)>; 32],
}

impl Credits<'_, '_> {
    fn counted(&mut self, earned: u64) -> R<u64> {
        let slot = &mut self.table[(earned % 32) as usize];
        if let Some((amount, counted)) = *slot
            && earned == amount
        {
            return Ok(counted);
        }
        let counted = self.kernel.apply(&[0, earned, earned, earned])?[3];
        *slot = Some((earned, counted));
        Ok(counted)
    }
}

pub struct Scan<'a, 'b, 'w> {
    q: &'a Program<'a>,
    credits: Credits<'a, 'b>,
    steer: &'a mut Kernel<'b>,
    output: &'a mut Output<'w>,
}

impl<'a, 'b, 'w> Scan<'a, 'b, 'w> {
    pub fn new(
        q: &'a Program<'a>,
        book: &'a mut Kernel<'b>,
        steer: &'a mut Kernel<'b>,
        output: &'a mut Output<'w>,
    ) -> Self {
        Self {
            q,
            credits: Credits {
                kernel: book,
                table: [None; 32],
            },
            steer,
            output,
        }
    }

    fn decide(&mut self, more: bool, terms: Option<&Terms>) -> R<(bool, bool)> {
        let (counted, target, ends, state) = terms.map_or((0, 0, 0, 0), |t| {
            (
                t.counted,
                t.fund.target,
                t.fund.ends(),
                if t.fund.right.is_some() { 2 } else { 1 },
            )
        });
        let v = self.steer.apply(&[
            self.q.cap,
            self.output.count + 1,
            u64::from(more),
            counted,
            target,
            self.q.gap,
            ends,
            self.q.until,
            state,
            self.q.selector,
        ])?;
        Ok((v[1] == 1, v[2] == 1))
    }
    fn details(&mut self, view: &View<'_>, t: &Terms, from: &str) -> R<()> {
        let mut entries = view.entries(&t.name, from)?.peekable();
        let mut records = Vec::with_capacity(PAGE);
        loop {
            records.clear();
            for row in entries.by_ref().take(PAGE) {
                let e = row?;
                let counted = self.credits.counted(e.earned)?;
                records.push(Order {
                    amount: e.amount,
                    counted,
                    earned: e.earned,
                    free: e.free,
                    offer: e.id,
                    payer: e.payer,
                    phase: e.phase,
                });
            }
            let more = match entries.peek() {
                Some(Ok(e)) => Some(format!("fund {} {}", t.name, e.id)),
                Some(Err(e)) => return Err(*e),
                None => None,
            };
            let advance = more.is_some();
            self.output
                .send_at(1, &t.header(more, Some(&records)), || {
                    Cursor::Orders(
                        t.name.clone(),
                        records.first().map(|o| o.offer.clone()).unwrap_or_default(),
                    )
                })?;
            if !self.decide(advance, None)?.0 {
                return Ok(());
            }
        }
    }
    pub fn run(&mut self, view: &View<'_>) -> R<()> {
        let Some(&key) = self.q.calls.names.first() else {
            let name = ["funds", "fund"][self.q.op as usize];
            return self
                .output
                .send(self.q.op, &json!({"error":"no_argument","name":name}));
        };
        if self.q.op == 1 {
            let Some(t) = view.terms(key.into()) else {
                return self.output.send(
                    1,
                    &lines::fault(&format!("fund_unknown: there is no fund {key}")),
                );
            };
            return self.details(
                view,
                &t,
                self.q.calls.names.get(1).copied().unwrap_or_default(),
            );
        }
        let start = self.q.calls.names.join(" ");
        let mut items = view.live(&start).peekable();
        loop {
            let mut terms = Vec::with_capacity(PAGE);
            let mut first = Name::default();
            for (place, name) in items.by_ref().take(PAGE) {
                if terms.is_empty() {
                    first = place;
                }
                terms.push(view.terms(name).ok_or((31, 0))?);
            }
            let mut rows = terms
                .iter()
                .map(|t| Listing::Fund(t.header(None, None)))
                .collect::<Vec<_>>();
            if let Some((place, _)) = items.peek() {
                rows.push(Listing::Next {
                    more: format!("funds {place}"),
                });
            }
            self.output.send_at(0, &rows, || Cursor::Funds(first))?;
            for t in &terms {
                if self.decide(false, Some(t))?.1 {
                    self.details(view, t, "")?;
                }
            }
            if !self.decide(items.peek().is_some(), None)?.0 {
                return Ok(());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn equal_slots_do_not_equate_distinct_credits() {
        let spec: serde_json::Value = serde_json::from_slice(crate::SPEC).unwrap();
        let code: Vec<u8> = serde_json::from_value(spec["code"][0].clone()).unwrap();
        let plan = wtn_zyme::compile(&code).unwrap();
        let mut actual = plan.kernel().unwrap();
        let mut reference = plan.kernel().unwrap();
        let mut credits = Credits {
            kernel: &mut actual,
            table: [None; 32],
        };
        let cases = [
            0,
            32,
            0,
            1_000_000_000,
            32,
            64,
            96,
            127,
            31,
            63,
            127,
            u64::MAX,
            31,
            1,
            20,
            21,
            40,
            41,
        ];
        for amount in cases.into_iter().chain(0..1024).flat_map(|x| [x, x]) {
            let want = reference.apply(&[0, amount, amount, amount]).map(|v| v[3]);
            assert_eq!(credits.counted(amount), want);
        }
    }
}
