use super::*;

pub(super) fn delta(
    [fund, mut rev]: [u64; 2],
    mut rows: Offers,
    through: u64,
    changes: &Value,
) -> Option<Value> {
    let rescan = || Some(json!({"rescan":true}));
    let mut work = 0usize;
    for batch in list(changes, 0, 256)? {
        let [key, at, edits] = tuple(batch)?;
        if id(key)? != fund || id(at)? != rev.checked_add(1)? {
            return rescan();
        }
        rev = id(at)?;
        let mut seen = BTreeSet::new();
        for edit in list(edits, 0, MAX)? {
            work = work.checked_add(1)?;
            if work > MAX {
                return None;
            }
            let [oid, payer, before, after, e, f] = tuple(edit)?;
            let next = Offer::from_fields([oid, payer, after, e, f])?;
            if !seen.insert(next.key) {
                return None;
            }
            match rows.get(&next.key) {
                Some(prior)
                    if !before.is_null()
                        && prior.live == phase(before)?
                        && prior.payer == next.payer =>
                {
                    ()
                }
                None if before.is_null() && rows.len() < MAX => (),
                _ => return rescan(),
            }
            rows.insert(next.key, next);
        }
    }
    if rev != through {
        return rescan();
    }
    let mut result = Index::load(&rows)?.data();
    result["revision"] = json!(rev);
    Some(result)
}

fn projection(items: &Value) -> Option<Index> {
    let mut index = Index::default();
    for item in list(items, 1, MAX)? {
        let [payer, count] = tuple(item)?;
        let n = num(count)?;
        index.active = index.active.checked_add(n)?;
        if index.active > MAX as u64 {
            return None;
        }
        let entry = index.owners.entry(party(payer)?).or_default();
        *entry = entry.checked_add(n)?;
    }
    Some(index)
}
fn payload(scope: &Value, next: u64, index: &Index) -> Value {
    json!([scope, next, index.owners.iter().collect::<Vec<_>>()])
}
pub(super) fn pack(scope: &Value, items: &Value, next: &Value) -> Option<Value> {
    pin(scope)?;
    packed(payload(scope, num(next)?, &projection(items)?))
}
pub(super) fn batch(actors: &Value, scope: &Value, encoded: &Value) -> Option<Value> {
    let [original, next, owners] = tuple(encoded)?;
    if pin(scope)? != pin(original)? || serde_json::to_vec(encoded).ok()?.len() > 65536 {
        return None;
    }
    let index = projection(owners)?;
    let next = num(next)?;
    if *encoded != payload(scope, next, &index) {
        return None;
    }
    let mut roles = vec![];
    for actor in list(actors, 1, 256)? {
        roles.push(index.role(&party(actor)?, next == 0));
    }
    Some(json!(roles))
}
pub(super) fn budget(
    actor: Option<Party>,
    scope: [u64; 2],
    pages: &Value,
    limit: &Value,
) -> Option<Value> {
    let limit = id(limit).filter(|n| *n <= 2)? as usize;
    let calls = list(pages, 0, limit)?.len();
    if calls == 0 {
        return Some(if actor.is_none() {
            json!(["defer", null])
        } else {
            json!(["next", 0])
        });
    }
    let found = scan(scope, pages)?;
    if actor.is_none() {
        return Some(json!(["defer", null]));
    }
    let role = found.index.role(&actor, found.next == 0);
    Some(if role == "active" {
        json!(["veto", null])
    } else if matches!(role, "left" | "absent") {
        json!(["clear", null])
    } else if found.next != 0 && calls < limit {
        json!(["next", found.next])
    } else {
        json!(["defer", null])
    })
}
