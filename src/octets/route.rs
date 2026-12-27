use super::{body::Reply, *};

struct Peer {
    stateless: bool,
    original: bool,
}

impl Peer {
    fn parse(peer: &Value) -> Option<Self> {
        let [protocol, original] = row(peer)?;
        let stateless = match protocol.as_str()? {
            "2025-11-25" => false,
            "2026-07-28" => true,
            _ => return None,
        };
        Some(Self {
            stateless,
            original: original.as_bool()?,
        })
    }

    fn plan(&self, method: Method, pin: Option<&str>) -> Value {
        let mut plan = json!({"method":method.name(),"arguments":{"original":true}});
        if self.stateless {
            plan["_meta"] = json!({
                "io.modelcontextprotocol/protocolVersion":"2026-07-28",
                "io.modelcontextprotocol/clientCapabilities":{}
            });
        } else {
            plan["initialize"] = json!({"protocolVersion":"2025-11-25"});
        }
        if method == Method::Claims {
            plan["arguments"]["include_text"] = true.into();
        }
        if let Some(pin) = pin {
            plan["arguments"]["revision"] = pin.into();
        }
        plan
    }
}

#[derive(Clone, Copy, Eq, Ord, PartialEq, PartialOrd)]
enum Method {
    Read,
    Reads,
    Claims,
}

impl Method {
    fn parse(v: &Value) -> Option<Self> {
        match v.as_str()? {
            "read" => Some(Self::Read),
            "reads" => Some(Self::Reads),
            "claims" => Some(Self::Claims),
            _ => None,
        }
    }

    fn name(self) -> &'static str {
        match self {
            Self::Read => "read",
            Self::Reads => "reads",
            Self::Claims => "claims",
        }
    }

    fn suitable(self, claim: bool, pinned: bool) -> bool {
        (!claim || self == Self::Claims) && (!pinned || self != Self::Read)
    }
}

fn needs_claim(v: &Value) -> Option<bool> {
    match v.as_str()? {
        "body" => Some(false),
        "claim_body" => Some(true),
        _ => None,
    }
}

pub(super) fn mode(peer: &Value, tool: &Value, need: &Value) -> Option<Value> {
    let peer = Peer::parse(peer)?;
    let method = Method::parse(tool)?;
    let claim = needs_claim(need)?;
    Some(if !peer.original {
        hold("original_required")
    } else if !method.suitable(claim, false) {
        hold("claim_required")
    } else {
        peer.plan(method, None)
    })
}

pub(super) fn bind(
    peer: &Value,
    tool: &Value,
    pin: &Value,
    host: &Value,
    wanted: &Value,
) -> Option<Value> {
    let peer = Peer::parse(peer)?;
    let method = Method::parse(tool).filter(|m| *m != Method::Read)?;
    let pin = revision(pin)?;
    let mut approved = BTreeMap::new();
    for item in rows(host, 1, 256)? {
        let [name, offset] = row(item)?;
        if approved.insert(id(name)?, offset.as_u64()?).is_some() {
            return None;
        }
    }
    let mut ids = Vec::new();
    for item in rows(wanted, 1, approved.len())? {
        let key = Source::parse(item)?;
        if key.pin != pin || approved.remove(key.id)? != key.offset {
            return None;
        }
        ids.push(key.id);
    }
    if !peer.original {
        return Some(hold("original_required"));
    }
    let mut result = peer.plan(method, Some(pin));
    result["arguments"]["ids"] = json!(ids);
    Some(result)
}

pub(super) fn choose(
    peer: &Value,
    need: &Value,
    visible: &Value,
    expected: &Value,
    pin: &Value,
    routes: &Value,
) -> Option<Value> {
    let peer = Peer::parse(peer)?;
    let claim = needs_claim(need)?;
    let visible = visible.as_bool()?;
    let want = Identity::parse(expected)?;
    let pin = if pin.is_null() {
        None
    } else {
        Some(revision(pin)?)
    };
    let mut seen = BTreeSet::new();
    let mut best = None;
    for item in rows(routes, 0, 3)? {
        let [tool, cost, value] = row(item)?;
        let method = Method::parse(tool)?;
        let cost = number(cost).filter(|n| *n > 0)?;
        if !seen.insert(method) {
            return None;
        }
        if value.is_null() {
            continue;
        }
        let Reply::Original(bytes) = Reply::parse(value)? else {
            continue;
        };
        if visible
            && peer.original
            && method.suitable(claim, pin.is_some())
            && want.matches(&bytes)
            && best.is_none_or(|prior| (cost, method) < prior)
        {
            best = Some((cost, method));
        }
    }
    Some(if !visible {
        hold("missing_scope")
    } else if !peer.original {
        hold("original_required")
    } else if let Some((cost, method)) = best {
        let mut plan = peer.plan(method, pin);
        plan["bytes"] = json!(cost);
        plan
    } else {
        hold("no_exact_route")
    })
}
