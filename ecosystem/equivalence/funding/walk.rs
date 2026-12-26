use crate::{
    Output, PAGE, R,
    codec::Program,
    stream::{Entry, State},
};
use deals::{Fund, Ledger};
use lines::Name;
use serde_json::{Value, json};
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

impl Terms {
    fn value(&self) -> Value {
        let f = &self.fund;
        let mut row = json!({
            "closes":f.closes,"counted":self.counted,"due":f.due,"for":(!f.by.is_empty()).then_some(&f.by),
            "fund":self.name,"orders":self.orders,"proof":f.proof,"state":f.state(self.today),
            "target":f.target,"today":self.today
        });
        if let Some(right) = &f.right {
            row["reserved"] = json!({"by":right.maker,"day":right.day,"request":right.request});
        }
        row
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
                    today: 0,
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
            Self::Sparse(s, file) => {
                Box::new(s.groups.get(name).ok_or((31, 0))?.entries(file, from))
            }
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

pub struct Scan<'a, 'b> {
    pub q: &'a Program<'a>,
    pub book: &'a mut Kernel<'b>,
    pub steer: &'a mut Kernel<'b>,
    pub output: &'a mut Output<'b>,
}

impl Scan<'_, '_> {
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
        let mut header = t.value();
        loop {
            let mut records = Vec::with_capacity(PAGE);
            for row in entries.by_ref().take(PAGE) {
                let e = row?;
                let counted = self.book.apply(&[0, e.earned, e.earned, e.earned])?[3];
                records.push(json!({"amount":e.amount,"counted":counted,"earned":e.earned,"free":e.free,"offer":e.id,"payer":e.payer,"phase":e.phase}));
            }
            header["offers"] = Value::Array(records);
            match entries.peek() {
                Some(Ok(e)) => header["more"] = Value::String(format!("fund {} {}", t.name, e.id)),
                Some(Err(e)) => return Err(*e),
                None => {
                    header.as_object_mut().ok_or((26, 0))?.remove("more");
                }
            }
            self.output.send(1, &header)?;
            if !self.decide(entries.peek().is_some(), None)?.0 {
                return Ok(());
            }
        }
    }
    pub fn run(&mut self, view: View<'_>) -> R<()> {
        let Some(&key) = self.q.calls.first() else {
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
            return self.details(&view, &t, self.q.calls.get(1).copied().unwrap_or_default());
        }
        let start = self.q.calls.join(" ");
        let mut items = view.live(&start).peekable();
        loop {
            let mut terms = Vec::with_capacity(PAGE);
            for (_, name) in items.by_ref().take(PAGE) {
                terms.push(view.terms(name).ok_or((31, 0))?);
            }
            let mut rows = terms.iter().map(Terms::value).collect::<Vec<_>>();
            if let Some((place, _)) = items.peek() {
                rows.push(json!({"more":format!("funds {place}")}));
            }
            self.output.send(0, &Value::Array(rows))?;
            for t in &terms {
                if self.decide(false, Some(t))?.1 {
                    self.details(&view, t, "")?;
                }
            }
            if !self.decide(items.peek().is_some(), None)?.0 {
                return Ok(());
            }
        }
    }
}
