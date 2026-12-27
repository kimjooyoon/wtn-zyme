use super::*;
use crate::library::hash;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct Version<'a> {
    id: u64,
    pub body: &'a str,
    pub size: usize,
    retracted: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Check<'a> {
    Digest(&'a str),
    Text(&'a str, usize),
    Program,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct Rule<'a> {
    pub id: u64,
    token: &'a str,
    env: u64,
    policy: &'a str,
    pub check: Check<'a>,
}

impl<'a> Rule<'a> {
    fn parse(row: &'a Value) -> Option<Self> {
        let [key, token, env, threshold, rules] = tuple(row)?;
        let token = token.as_str().filter(|s| s.len() <= 71)?;
        let (kind, hex) = token.split_once('-')?;
        let expected = digest(hex)?;
        let policy = threshold.as_str()?;
        if !matches!(policy, "proved" | "tested" | "assumed") {
            return None;
        }
        let check = match (kind, rules) {
            ("sha256", Value::Null) => Check::Digest(expected),
            ("check", Value::Null) => Check::Program,
            ("check", Value::String(s)) if s.len() <= MAX_BODY && sha(s.as_bytes()) == expected => {
                Check::Text(s, text::validate(s)?)
            }
            _ => return None,
        };
        Some(Self {
            id: id(key)?,
            token,
            env: id(env)?,
            policy,
            check,
        })
    }

    fn terms(self) -> (&'static str, &'a str, u64, &'a str) {
        let kind = match self.check {
            Check::Digest(_) => "digest",
            Check::Text(..) => "text",
            Check::Program => "program",
        };
        (kind, self.token, self.env, self.policy)
    }
}

#[derive(Clone, Copy)]
pub(super) struct Claim<'a> {
    pub order: u64,
    paid: bool,
    pub origin: Option<u64>,
    pub version: Version<'a>,
    source: Option<(u64, Rule<'a>)>,
    pub want: Rule<'a>,
    local: u64,
}

impl Claim<'_> {
    fn pending(&self) -> Option<&'static str> {
        if !self.paid {
            return Some("unpaid");
        }
        if self.origin.is_none() {
            return Some("no_origin");
        }
        if self.version.retracted {
            return Some("retracted");
        }
        if let Some((version, proof)) = self.source {
            if version != self.version.id {
                return Some("proof_version");
            }
            if matches!(proof.check, Check::Digest(d) if d != self.version.body) {
                return Some("proof_body");
            }
        }
        None
    }

    pub fn subject(&self) -> Value {
        match self.pending() {
            Some(reason) => json!([self.order, "pending", reason]),
            None => json!([self.order, "subject", self.version.id]),
        }
    }

    fn local_test(&self) -> bool {
        self.want.env == self.local && self.want.policy != "proved"
    }

    pub fn exact(&self) -> bool {
        self.pending().is_none()
            && self.local_test()
            && self
                .source
                .is_some_and(|(_, rule)| rule.terms() == self.want.terms())
    }

    fn memo_key(&self, pin: &[u64; 5]) -> String {
        hash(&json!([
            "zyme.evidence.v1",
            pin,
            self.origin,
            self.version.id,
            self.version.body,
            self.version.size,
            self.want.terms()
        ]))
    }

    pub fn ticket(&self, key: &str) -> Value {
        let source = self.source.map(|(v, rule)| (v, rule.id, rule.terms()));
        let binding = hash(&json!([
            "zyme.pending.v1",
            key,
            self.order,
            source,
            self.want.id
        ]));
        json!([self.order, self.want.id, binding])
    }
}

pub(super) struct Evidence<'a> {
    pin: [u64; 5],
    pub claims: Vec<Claim<'a>>,
}

impl<'a> Evidence<'a> {
    pub fn parse(args: &[&'a Value]) -> Option<Self> {
        let [market, session, actor, revision, env] = tuple(args[0])?;
        let local = id(env)?;
        let pin = [
            id(market)?,
            id(session)?,
            number(actor)?,
            id(revision)?,
            local,
        ];
        let mut versions = BTreeMap::new();
        for row in list(args[1], MAX_ROWS)? {
            let [key, body, size, withdrawn] = tuple(row)?;
            let version = Version {
                id: id(key)?,
                body: digest(body.as_str()?)?,
                size: id(size)? as usize,
                retracted: bit(withdrawn)?,
            };
            if version.size > MAX_BODY || versions.insert(version.id, version).is_some() {
                return None;
            }
        }
        let mut rules = BTreeMap::new();
        for row in list(args[2], MAX_ROWS)? {
            let rule = Rule::parse(row)?;
            if rules.insert(rule.id, rule).is_some() {
                return None;
            }
        }
        let mut orders = BTreeMap::new();
        let mut origins = BTreeMap::new();
        let mut claims = Vec::new();
        for row in list(args[3], MAX_ROWS)? {
            let [order, paid, offset, version, proof, want] = tuple(row)?;
            let order = id(order)?;
            let paid = bit(paid)?;
            let version = *versions.get(&id(version)?)?;
            let source = if proof.is_null() {
                None
            } else {
                let [subject, rule] = tuple(proof)?;
                Some((id(subject)?, *rules.get(&id(rule)?)?))
            };
            let origin = if offset.is_null() {
                None
            } else {
                let at = offset.as_u64()?;
                let extent = (version.body, version.size);
                if origins.insert(at, extent).is_some_and(|old| old != extent) {
                    return None;
                }
                Some(at)
            };
            let identity = (paid, origin, version.id, source);
            if orders
                .insert(order, identity)
                .is_some_and(|old| old != identity)
            {
                return None;
            }
            let want = *rules.get(&id(want)?)?;
            claims.push(Claim {
                order,
                paid,
                origin,
                version,
                source,
                want,
                local,
            });
        }
        (!claims.is_empty()).then_some(Self { pin, claims })
    }

    pub fn decide(&self, access: &Access, resume: Option<&Value>) -> Option<Vec<Decision>> {
        let mut tickets = BTreeMap::new();
        if let Some(input) = resume {
            let rows = list(input, self.claims.len()).filter(|r| !r.is_empty())?;
            for row in rows.iter().rev() {
                let [order, rule, key] = tuple(row)?;
                digest(key.as_str()?)?;
                tickets
                    .entry((id(order)?, id(rule)?))
                    .or_insert_with(Vec::new)
                    .push(row);
            }
        }
        let mut decisions = Vec::with_capacity(self.claims.len());
        for c in &self.claims {
            if resume.is_some() {
                let ticket = tickets.get_mut(&(c.order, c.want.id)).and_then(Vec::pop);
                if c.exact() || ticket.is_none_or(|t| c.ticket(&c.memo_key(&self.pin)) != *t) {
                    decisions.push(Decision::Pending);
                    continue;
                }
            }
            let decision = if c.exact() {
                Decision::Paid
            } else if c.pending().is_some()
                || !c.local_test()
                || !access.visible.contains(&c.order)
                || c.want.check == Check::Program
            {
                Decision::Pending
            } else {
                let key = c.memo_key(&self.pin);
                match access.memo.get(key.as_str()) {
                    Some((true, "tested")) if !matches!(c.want.check, Check::Digest(d) if d != c.version.body) => {
                        Decision::Matched
                    }
                    Some((true, "failed")) if !matches!(c.want.check, Check::Digest(d) if d == c.version.body) => {
                        Decision::Mismatch
                    }
                    _ => Decision::Check(key),
                }
            };
            decisions.push(decision);
        }
        Some(decisions)
    }
}

pub(super) enum Decision {
    Paid,
    Check(String),
    Matched,
    Mismatch,
    Pending,
}

impl Decision {
    pub fn key(&self) -> Option<&str> {
        match self {
            Self::Check(key) => Some(key),
            _ => None,
        }
    }

    pub fn label(&self) -> &'static str {
        match self {
            Self::Paid => "paid",
            Self::Check(_) => "recheck",
            Self::Matched => "matched",
            Self::Mismatch => "mismatch",
            Self::Pending => "pending",
        }
    }
}

pub(super) struct Access<'a> {
    visible: BTreeSet<u64>,
    memo: BTreeMap<&'a str, (bool, &'a str)>,
}

fn stamp(v: &Value) -> Option<[u64; 4]> {
    let [market, session, actor, revision] = tuple(v)?;
    Some([id(market)?, id(session)?, number(actor)?, id(revision)?])
}

impl<'a> Access<'a> {
    pub fn parse(evidence: &Evidence, grants: &Value, cache: Option<&'a Value>) -> Option<Self> {
        let [start, checked, seal, rows] = tuple(grants)?;
        let pin = stamp(start)?;
        let head = stamp(checked)?;
        let fresh = stamp(seal)? == head
            && pin == evidence.pin[..4]
            && pin[2] != 0
            && head[..3] == pin[..3]
            && head[3] >= pin[3];
        let mut orders: BTreeSet<_> = evidence.claims.iter().map(|c| c.order).collect();
        let mut visible = BTreeSet::new();
        for row in list(rows, MAX_ROWS)? {
            let [order, before, live, shown] = tuple(row)?;
            let order = id(order)?;
            if !orders.remove(&order) {
                return None;
            }
            let flags = [bit(before)?, bit(live)?, bit(shown)?];
            if fresh && flags == [true; 3] {
                visible.insert(order);
            }
        }
        let mut memo = BTreeMap::new();
        if let Some(rows) = cache {
            for row in list(rows, MAX_ROWS)? {
                let [key, replay, scope] = tuple(row)?;
                let key = digest(key.as_str()?)?;
                let scope = scope.as_str()?;
                if !matches!(
                    scope,
                    "tested" | "failed" | "unverified" | "assumed" | "proved" | "out_of_scope"
                ) || memo.insert(key, (bit(replay)?, scope)).is_some()
                {
                    return None;
                }
            }
        }
        Some(Self { visible, memo })
    }
}
