use super::*;

pub(super) fn resolve(who: Option<u64>, fund: u64, request: u64, prior: &Value) -> Option<Value> {
    let mut seen = BTreeSet::new();
    let mut unresolved = who.is_none();
    let mut result = json!(["fresh", null]);
    for row in list(prior, 0, 256)? {
        let [maker, req, old, right] = tuple(row)?;
        let (maker, req, old, right) = (known(maker)?, id(req)?, id(old)?, id(right)?);
        if !seen.insert((maker, req)) {
            return None;
        }
        if req != request {
            continue;
        }
        if maker.is_none() {
            unresolved = true;
        } else if maker == who {
            result = if old == fund {
                json!(["prior", right])
            } else {
                json!(["request_reused", null])
            };
        }
    }
    Some(if unresolved {
        json!(["unknown", null])
    } else {
        result
    })
}

pub(super) fn balance(host: Option<u64>, f: Fund, right: &Value, states: &Value) -> Option<Value> {
    let [owner, ids] = tuple(right)?;
    let maker = known(owner)?;
    let mut selected = BTreeSet::new();
    for v in list(ids, 1, 1024)? {
        if !selected.insert(id(v)?) {
            return None;
        }
    }
    let mut pending = vec![];
    let mut current = matches!(f.phase, 1 | 3)
        && selected.len() as u64 == f.orders
        && host.is_some()
        && host == maker
        && gate(maker, f.designated) == "detail";
    let mut seen = BTreeSet::new();
    for row in list(states, 0, 1024)? {
        let [key, state] = tuple(row)?;
        let key = id(key)?;
        if !seen.insert(key) {
            return None;
        }
        current &= selected.remove(&key);
        match state.as_str()? {
            "offered" | "open" if f.phase == 1 => pending.push(key),
            "offered" | "open" | "paid" | "cancelled" | "expired" | "ignored" => (),
            _ => return None,
        }
    }
    Some(if current && selected.is_empty() {
        json!([f.total, pending])
    } else {
        json!(["refresh"])
    })
}

fn result(code: &str, next: &str) -> Value {
    json!({"code":code,"next":next})
}
pub(super) fn advice(args: &[&Value]) -> Option<Value> {
    let [host, request, prior, terms, pages] = args else {
        return None;
    };
    let f = Fund::load(terms)?;
    let who = known(host)?;
    let status = resolve(who, f.scope[0], id(request)?, prior)?;
    let request = status[0].as_str()?;
    if request != "fresh" {
        return Some(result(
            request,
            if request == "prior" {
                "review_right"
            } else {
                "review_request"
            },
        ));
    }
    let summary = f.summary(who);
    if summary != "detail" {
        return Some(result(
            summary,
            match summary {
                "fund_reserved" => "review_right",
                "below_target" => "review_target",
                "unknown" => "refresh",
                _ => "skip",
            },
        ));
    }
    if pages.is_null() || list(pages, 0, 16)?.is_empty() {
        return Some(result("unknown", "detail"));
    }
    let Some(index) = f.detail(pages)? else {
        return Some(result("unknown", "refresh"));
    };
    Some(match index.maker(who?) {
        "active" => result("maker_refused", "skip"),
        "unknown" => result("unknown", "refresh"),
        _ => {
            json!({"code":"eligible","next":"host_review","pin":crate::library::hash(&json!(["fund/1",args]))})
        }
    })
}

pub(super) fn packet(before: &Value, args: &[&Value]) -> Option<Value> {
    let fields = before.as_object()?;
    if !before["code"].is_string()
        || !before["next"].is_string()
        || fields
            .keys()
            .any(|k| !matches!(k.as_str(), "code" | "next" | "pin"))
    {
        return None;
    }
    let current = advice(args)?;
    if current != *before || current["code"] != "eligible" {
        return Some(json!({"refresh":true,"write":false}));
    }
    let [host, request, _, terms, _] = args else {
        return None;
    };
    Some(json!({"unsigned":[host,request,terms,current["pin"]],"write":false}))
}
