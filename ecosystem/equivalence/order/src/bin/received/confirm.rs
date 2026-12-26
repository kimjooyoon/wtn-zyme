use super::{
    Frame, HOST, Kernel, Ledger, Phase, R, Scope, Value, earn, inspect, length, policy, purchase,
    respond, take,
};
use std::{borrow::Cow, collections::BTreeMap, fmt::Write as _};

#[path = "approved.rs"]
pub(super) mod approved;
#[path = "follow.rs"]
pub(super) mod follow;
#[path = "span.rs"]
pub(super) mod span;

pub(super) const SPEC: &[u8] = include_bytes!("../../../received.confirm.json");
pub(super) const CODE: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/22"));

struct Request<'a> {
    names: Vec<&'a str>,
    slots: &'a [u8],
    first: u64,
    mode: u8,
    quote: String,
    free: u64,
    offers: Vec<Cow<'a, str>>,
}

struct Term<'a> {
    rank: usize,
    maker: &'a str,
    amount: u64,
    proof: &'a str,
}

struct Rules<'a> {
    actor: &'a str,
    spec: &'a Value,
    prior: &'a Value,
    reader: &'a inspect::Policy,
    kernel: Kernel<'a>,
    by_reference: bool,
    scope: Option<(&'a str, &'a str)>,
}

fn calls(data: &mut &[u8], n: usize) -> R<(u64, u8)> {
    let first = earn::word(data, 0)?;
    let mode = take(data, 1)?[0];
    if !(1..1 << 53).contains(&first) || mode > 2 {
        return Err((26, 0));
    }
    let room = (1u64 << 53) - first;
    if mode != 0 && n as u64 + 2 > room {
        return Err((26, room as usize));
    }
    Ok((first, mode))
}

impl<'a> Request<'a> {
    fn decode(mut data: &'a [u8], n: usize) -> R<Self> {
        let names = earn::dictionary(&mut data)?;
        if names.len() > n {
            return Err((4, 0));
        }
        let slots = take(&mut data, n)?;
        let mut used = [false; 128];
        for (i, &k) in slots.iter().enumerate() {
            let key = usize::from(k);
            if key >= names.len() {
                return Err((26, i));
            }
            used[key] = true;
        }
        if let Some(i) = used[..names.len()].iter().position(|seen| !*seen) {
            return Err((26, i));
        }
        let (first, mode) = calls(&mut data, n)?;
        let quote = lines::to_hex(take(&mut data, 32)?);
        let free = earn::word(&mut data, 0)?;
        let m = length(&mut data)?;
        if !(1..=256).contains(&m) {
            return Err((4, 0));
        }
        let host: Value = serde_json::from_slice(HOST).map_err(|_| (27, 0))?;
        let actors = &host["actors"];
        let mut offers = Vec::with_capacity(m);
        for i in 0..m {
            let tag = take(&mut data, 1)?[0];
            let line = match tag {
                0 => {
                    let size = length(&mut data)?;
                    let text = str::from_utf8(take(&mut data, size)?).map_err(|_| (26, i))?;
                    if text.is_empty()
                        || text.contains(['\0', '\r', '\n'])
                        || (!text.is_ascii()
                            && !text.starts_with('#')
                            && !text
                                .strip_prefix("offer ")
                                .and_then(|s| s.split_once(' '))
                                .is_some_and(|(key, tail)| names.contains(&key) && tail.is_ascii()))
                    {
                        return Err((26, i));
                    }
                    Cow::Borrowed(text)
                }
                1..=3 => {
                    let parts = take(&mut data, 3)?;
                    let name = names.get(usize::from(parts[0])).ok_or((26, i))?;
                    let who = |k: u8| actors[usize::from(k)].as_str().ok_or((26, i));
                    let amount = earn::word(&mut data, i)?;
                    let mut line = format!(
                        "offer {name} {} {amount} {}",
                        who(parts[1])?,
                        who(parts[2])?
                    );
                    if tag > 1 {
                        line.push_str(if tag == 2 { " sha256-" } else { " check-" });
                        line.push_str(&lines::to_hex(take(&mut data, 32)?));
                    }
                    Cow::Owned(line)
                }
                _ => return Err((26, i)),
            };
            offers.push(line);
        }
        if !data.is_empty() {
            return Err((27, n));
        }
        Ok(Self {
            names,
            slots,
            first,
            mode,
            quote,
            free,
            offers,
        })
    }

    fn confirmed(&self, spec: &Value, scope: Option<(&str, &str)>) -> R<bool> {
        let domain: Vec<u8> =
            serde_json::from_value(spec["domain"].clone()).map_err(|_| (27, 0))?;
        let mut preimage = String::from_utf8(domain).map_err(|_| (27, 0))?;
        write!(preimage, "{}", self.free).map_err(|_| (27, 0))?;
        for line in &self.offers {
            preimage.push('\n');
            preimage.push_str(line);
        }
        let terms = deals::hash(preimage.as_bytes());
        let quote = if let Some((domain, approval)) = scope {
            deals::hash(&serde_json::to_vec(&(domain, approval, terms)).map_err(|_| (27, 0))?)
        } else {
            terms
        };
        Ok(quote == self.quote)
    }

    fn approve<'b>(
        &'b self,
        actor: &str,
        confirmed: bool,
        terms: &mut BTreeMap<&'b str, Term<'b>>,
    ) -> R<u64> {
        for line in &self.offers {
            if line.starts_with('#') {
                continue;
            }
            let mut fields = line.split(' ');
            let Some(key) = fields
                .next()
                .filter(|&key| key == "offer")
                .and_then(|_| fields.next())
            else {
                return Ok(2);
            };
            let (Some(payer), Some(quantity), Some(maker)) =
                (fields.next(), fields.next(), fields.next())
            else {
                return Ok(2);
            };
            let proof = fields.next().unwrap_or_default();
            if payer != actor
                || maker.is_empty()
                || fields.next().is_some()
                || key.is_empty()
                || key.contains(['#', '"'])
                || key.chars().any(|c| c.is_control() || c.is_whitespace())
            {
                return Ok(3);
            }
            let Ok(amount) = quantity.parse::<u64>() else {
                return Ok(4);
            };
            let rank = terms.len();
            if terms
                .insert(
                    key,
                    Term {
                        rank,
                        maker,
                        amount,
                        proof,
                    },
                )
                .is_some()
            {
                return Ok(5);
            }
        }
        if terms.len() != self.slots.len() {
            return Ok(6);
        }
        Ok(if confirmed { 0 } else { 7 })
    }

    fn evaluate(&self, db: &Ledger, version: &str, mut rules: Rules<'_>) -> R<(Vec<u8>, u64)> {
        let mut lookup = db.claim_views();
        for (i, key) in self.names.iter().enumerate() {
            if !key.is_ascii() && lookup(key).is_none() {
                return Err((26, i));
            }
        }
        let mut terms = BTreeMap::new();
        let confirmed = self.confirmed(rules.spec, rules.scope)?;
        if rules.by_reference && !confirmed {
            return Err((31, 5));
        }
        let mut status = self.approve(rules.actor, confirmed, &mut terms)?;
        let mut page = purchase::Page::default();
        let mut reads = Vec::new();
        for (i, &slot) in self.slots.iter().enumerate() {
            let key = self.names[usize::from(slot)];
            let term = terms.remove(key);
            let mut inputs = [0u64; 12];
            inputs[0] = status;
            inputs[1] = term.is_some().into();
            inputs[10] = self.mode.into();
            if let Some(claim) = lookup(key) {
                inputs[2] = 1;
                inputs[3] = (claim.payer == rules.actor).into();
                inputs[5] = claim.amount;
                inputs[11] = matches!(claim.phase, Phase::Offered | Phase::Cancelled).into();
                if let Some(approved) = &term {
                    inputs[4] = approved.amount;
                    inputs[7] = (approved.maker == claim.by).into();
                    inputs[8] = (approved.proof == claim.proof).into();
                }
                if let Some(net) = claim.payout() {
                    inputs[6] = 1;
                    let row = page.paid([
                        claim.amount,
                        deals::fee(claim.amount),
                        net.sum(),
                        net.free,
                        net.earned,
                        claim.since,
                    ]);
                    inputs[9] = (row[0] == inputs[4]
                        && row[1] == row[0].div_ceil(20)
                        && row[2].checked_add(row[1]) == Some(row[0])
                        && row[3] == u64::from(claim.paid_free)
                        && row[3].checked_add(row[4]) == Some(row[2])
                        && row[5] == claim.since)
                        .into();
                } else {
                    page.other(claim.phase_name().into());
                }
            } else {
                page.other(Value::Null);
            }
            let &[decision, read] = rules.kernel.apply(&inputs)? else {
                return Err((26, i));
            };
            status = decision;
            if read == 1 {
                if inputs[3] != 1 {
                    return Err((18, i));
                }
                reads.push((term.ok_or((26, i))?.rank, key));
            }
        }
        let mut result = page.result(db.day, version, rules.prior);
        let mut binding = rules.spec["binding"].clone();
        if rules.scope.is_some() {
            binding["v"] = 2.into();
        }
        let label = rules.spec["status"][status as usize]
            .as_str()
            .ok_or((26, 0))?;
        binding[if status < 2 { "payment" } else { "reason" }] = label.into();
        binding["orders"] = self.slots.len().into();
        binding["quote_id"] = self.quote.as_str().into();
        result["structuredContent"]["purchase"] = binding;
        let mut out = Vec::new();
        respond(&mut out, self.first, &result, 0)?;
        if self.mode != 0 && status < 2 {
            reads.sort_unstable_by_key(|entry| entry.0);
            purchase::deliver(
                &mut out,
                self.first,
                &reads,
                rules.reader.reader(db, rules.actor)?,
                rules.prior,
            )?;
        }
        Ok((out, status))
    }
}

struct Policy {
    spec: Value,
    prior: Value,
    reader: inspect::Policy,
    plan: wtn_zyme::Plan,
}

impl Policy {
    fn load() -> R<Self> {
        let spec: Value = serde_json::from_slice(SPEC).map_err(|_| (27, 0))?;
        let prior: Value = serde_json::from_slice(purchase::SPEC).map_err(|_| (27, 0))?;
        if spec["base"][1] != deals::hash(purchase::SPEC)
            || prior["base"][1] != deals::hash(earn::SPEC)
        {
            return Err((31, 2));
        }
        earn::verify()?;
        let reader = inspect::Policy::load()?;
        let plan = policy(&spec, CODE, 12, 2)?;
        Ok(Self {
            spec,
            prior,
            reader,
            plan,
        })
    }

    fn rules<'a>(&'a self, actor: &'a str, by_reference: bool) -> R<Rules<'a>> {
        Ok(Rules {
            actor,
            spec: &self.spec,
            prior: &self.prior,
            reader: &self.reader,
            kernel: self.plan.kernel()?,
            by_reference,
            scope: None,
        })
    }
}

pub(super) fn run(mut frame: Frame<'_>, actor: &str) -> R<Vec<u8>> {
    enum Source<'a> {
        Full(Request<'a>),
        Stored(span::Span<'a>, std::fs::File),
    }
    let grant = (frame.version == 26)
        .then(|| approved::Approval::decode(&mut frame.data))
        .transpose()?;
    let stored = frame.version == 23 || grant.as_ref().is_some_and(|g| g.stored);
    let mut scope;
    let source = if stored {
        let reference = span::Span::decode(&frame)?;
        scope = Scope::open(true)?;
        Source::Stored(reference, scope.bound.as_ref().ok_or((18, 0))?.records()?)
    } else {
        let query = Request::decode(frame.data, frame.n)?;
        scope = Scope::open(true)?;
        Source::Full(query)
    };
    let policy = Policy::load()?;
    scope.paired(&frame.versions, |_, db| {
        let rows;
        let expanded;
        let request = match &source {
            Source::Full(request) => request,
            Source::Stored(reference, file) => {
                rows = reference.load(file, db)?;
                expanded = reference.request(&rows)?;
                &expanded
            }
        };
        let mut rules = policy.rules(actor, stored)?;
        let extra = if let Some(grant) = &grant {
            rules.scope = Some((&grant.domain, &grant.binding));
            grant.extra
        } else {
            0
        };
        let (reply, status) = request.evaluate(db, &frame.versions[1], rules)?;
        if extra != 0 && status >= 2 {
            return Err((18, 0));
        }
        follow::sequence::batch(reply, request.first, frame.n, request.mode, extra)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn first_failure_and_optional_reads() {
        let spec: Value = serde_json::from_slice(SPEC).unwrap();
        let plan = policy(&spec, CODE, 12, 2).unwrap();
        let mut kernel = plan.kernel().unwrap();
        for prior in 0..=12 {
            for mask in 0..512u64 {
                let bit = |i: u64| mask >> i & 1;
                let amount = if bit(3) == 1 { u64::MAX } else { u64::MAX - 1 };
                let expected = match () {
                    _ if prior >= 2 => prior,
                    _ if bit(0) == 0 => 8,
                    _ if bit(1) == 0 => 9,
                    _ if bit(2) == 0 || bit(3) == 0 => 10,
                    _ if bit(4) == 0 => 1,
                    _ if bit(5) == 0 || bit(6) == 0 => 11,
                    _ if bit(7) == 0 => 12,
                    _ => prior,
                };
                for mode in 0..=2 {
                    let read = expected < 2 && (mode == 1 || mode == 2 && bit(8) == 0);
                    let row = [
                        prior,
                        bit(0),
                        bit(1),
                        bit(2),
                        amount,
                        u64::MAX,
                        bit(4),
                        bit(5),
                        bit(6),
                        bit(7),
                        mode,
                        bit(8),
                    ];
                    assert_eq!(kernel.apply(&row).unwrap(), [expected, read.into()]);
                }
            }
        }
    }
}
