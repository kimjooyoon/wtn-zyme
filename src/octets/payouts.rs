use super::{body::Reply, orders::phase, *};

const FIELDS: [&str; 6] = ["gross", "fee", "net", "free", "earned", "day"];

fn payout(row: &Value, claim: &Value) -> Option<()> {
    let paid = claim["paid"].as_object()?;
    let cells = rows(row, FIELDS.len(), FIELDS.len())?;
    (paid.len() == cells.len()
        && FIELDS
            .iter()
            .zip(cells)
            .all(|(name, v)| v.is_u64() && paid.get(*name) == Some(v)))
    .then_some(())
}

fn source(index: usize, claim: &Value, slots: &[[Option<usize>; 3]]) -> Option<Option<usize>> {
    let value = claim.get("text")?;
    if value.is_null() {
        return Some(None);
    }
    if let Some(alias) = value.as_u64() {
        let alias = usize::try_from(alias).ok()?;
        return (slots.get(alias)?[2] == Some(alias)).then_some(Some(alias));
    }
    match Reply::decode(value, true)? {
        Reply::Original(_) => Some(Some(index)),
        Reply::Withheld if value["withheld"] == "not_paid" => Some(None),
        _ => None,
    }
}

pub(crate) fn join(pin: &Value, names: &Value, receipts: &Value, claims: &Value) -> Option<Value> {
    let ids = rows(names, 1, 256)?;
    let n = ids.len();
    if !revision(pin)?.starts_with("snapshot-")
        || &receipts["revision"] != pin
        || &claims["revision"] != pin
        || receipts["columns"] != json!(FIELDS)
        || receipts.get("purchase").is_some()
        || !receipts["next_cursor"].is_null()
        || !receipts["next"].is_null()
        || !claims["next_index"].is_null()
    {
        return None;
    }
    let positions = rows(&receipts["positions"], n, n)?;
    let records = rows(&receipts["rows"], 0, n)?;
    let items = rows(&claims["items"], n, n)?;
    let mut used = 0;
    let mut orders = BTreeMap::new();
    let mut slots: Vec<[Option<usize>; 3]> = Vec::with_capacity(n);
    for (i, name) in ids.iter().enumerate() {
        let key = id(name)?;
        let first = *orders.entry(key).or_insert(i);
        let item = &items[i];
        let pos = &positions[i];
        let (paid, body) = if pos.is_null() {
            if item.as_object()?.len() != 2
                || item.get("id")? != name
                || item["error"].as_str()?.is_empty()
            {
                return None;
            }
            (None, None)
        } else {
            if item.get("claim")? != name || item.get("error").is_some() {
                return None;
            }
            let p = phase(&item["phase"])?;
            let paid = if p == "paid" {
                id(item.get("payer")?)?;
                id(item.get("by")?)?;
                let k = number(pos)?;
                if k > used {
                    return None;
                }
                payout(records.get(k)?, item)?;
                used += usize::from(k == used);
                Some(k)
            } else {
                if pos != p || !item["paid"].is_null() {
                    return None;
                }
                None
            };
            (paid, source(i, item, &slots)?)
        };
        let slot = [Some(first), paid, body];
        if first != i {
            let prior = &items[first];
            if slot != slots[first]
                || item["phase"] != prior["phase"]
                || item["payer"] != prior["payer"]
                || item["by"] != prior["by"]
                || (body.is_none() && item["text"] != prior["text"])
            {
                return None;
            }
        }
        slots.push(slot);
    }
    (used == records.len()).then(|| json!([64, 111, pin, slots, false]))
}
