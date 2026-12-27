mod session;
use super::*;
use wtn_zyme::book::market::{self, Choice, Policy};

fn read(input: impl Read) -> R<Value> {
    let bytes = packet(input, 768)?;
    let data = serde_json::from_slice(&bytes).map_err(|_| (13, 0))?;
    if serde_json::to_vec(&data).map_err(|_| (13, 0))? != bytes {
        return Err((27, 0));
    }
    Ok(data)
}

fn choose(doc: &Ledger, policy: Policy, pin: &Revision) -> R<Choice> {
    let (actor, range) = policy.range();
    let who = name!("a{actor}");
    let p = purse(doc, actor.into());
    let available = p.free.checked_add(p.earned).ok_or((7, 0))?;
    let mut offers = Vec::new();
    for id in range {
        let Some(c) = doc.active_claim(&name!("c{id}")) else {
            continue;
        };
        if c.phase != Phase::Offered
            || !c.proof.is_empty()
            || c.payer == who.as_str()
            || (!c.by.is_empty() && c.by != who.as_str())
        {
            continue;
        }
        let bond = u32::try_from(deals::bond(c.amount)).map_err(|_| (7, 0))?;
        offers.push((id, bond, u8::from(!c.by.is_empty())));
    }
    policy.choose(pin, available, offers)
}

impl Host {
    fn pick(&mut self, policy: Policy, pin: &Revision) -> R<(Choice, String)> {
        let (guard, _) = self.lock(true)?;
        let (doc, current) = self.store.read_versioned().map_err(|_| (10, 0))?;
        if revision(&current)? != *pin {
            return Err((19, 0));
        }
        let choice = choose(doc, policy, pin)?;
        drop(guard);
        Ok((choice, current))
    }

    pub fn read_market(
        dir: &Path,
        scope: Scope,
        expected: Revision,
        page: bool,
        input: impl Read,
    ) -> R<Value> {
        let request = read(input)?;
        let (policy, window) = if page {
            let (draft, at, take): (Value, usize, usize) =
                serde_json::from_value(request).map_err(|_| (27, 0))?;
            if !(1..=32).contains(&take) || at >= 65536 {
                return Err((4, 0));
            }
            (Policy::parse(&draft[3][0])?, Some((draft, at, take)))
        } else {
            (Policy::parse(&request)?, None)
        };
        policy.read(&scope.words())?;
        let mut host = Self::access(dir, scope, false)?;
        let (choice, _) = host.pick(policy, &expected)?;
        if let Some((draft, at, take)) = window {
            if draft != choice.draft {
                return Err((31, 0));
            }
            choice.page(at, take)
        } else {
            Ok(choice.draft)
        }
    }

    pub fn commit_market(
        dir: &Path,
        scope: Scope,
        expected: Revision,
        tag: Revision,
        input: impl Read,
        out: impl Write,
    ) -> R<()> {
        let draft = read(input)?;
        let policy = market::review(&draft, &expected, &tag, &scope.words())?;
        let mut host = Self::access(dir, scope, false)?;
        let (choice, current) = host.pick(policy, &expected)?;
        if choice.draft != draft {
            return Err((31, 0));
        }
        host.finish_market(policy, choice, &current, out)
    }

    fn finish_market(
        &mut self,
        policy: Policy,
        choice: Choice,
        current: &str,
        out: impl Write,
    ) -> R<()> {
        let actor = policy.range().0;
        let n = choice.offers.len();
        let len = choice.draft[3][3][4].as_u64().ok_or((31, 0))? as usize;
        let mut rows = String::with_capacity(len);
        for (i, (id, bond, _)) in choice.offers.into_iter().enumerate() {
            post::claim_statement(&mut rows, [8, actor.into(), id.into(), bond.into()])
                .ok_or((27, i))?;
            rows.push('\n');
        }
        if rows.len() != len {
            return Err((31, 0));
        }
        self.finish_claims(&rows, current, n, std::iter::once((actor, None)), out)
    }
}
