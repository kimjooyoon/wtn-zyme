use super::*;

fn stamp(ticket: &Value, page: &Value) -> Option<Value> {
    let revision = page.get("revision")?.as_str()?;
    if !pin(revision) {
        return None;
    }
    let bytes = serde_json::to_vec(&("zyme.receipts.1", ticket, page)).ok()?;
    if bytes.len() > 1 << 20 {
        return None;
    }
    Some(json!([revision, hex::encode(Sha256::digest(bytes))]))
}

impl Review<'_> {
    pub fn witness(
        &self,
        saved: &Value,
        query: &Value,
        revision: &str,
        page: &Value,
    ) -> Option<Value> {
        if !matches!(self.kind, Kind::Purchase)
            || !self.bound(saved)
            || query.as_object()?.len() != 2
            || query["name"] != "receipts"
            || query["arguments"] != self.arguments
            || page["revision"] != revision
        {
            return None;
        }
        stamp(saved, page)
    }

    fn join(mut self, ticket: &Value, anchor: &Value, page: &Value) -> Option<Value> {
        if !matches!(self.kind, Kind::Purchase)
            || !self.bound(ticket)
            || page.as_object()?.len() != 6
            || page["columns"] != json!(["gross", "fee", "net", "free", "earned", "day"])
            || &stamp(ticket, page)? != anchor
        {
            return None;
        }
        let purchase = &page["purchase"];
        let source = &self.arguments["purchase"];
        let ids = self.arguments["ids"].as_array()?;
        let positions = page["positions"].as_array()?;
        let rows = page["rows"].as_array()?;
        let day = page["day"].as_u64()?;
        if purchase.as_object()?.len() != 8
            || purchase["v"] != source["v"]
            || purchase["quote_id"] != source["quote_id"]
            || purchase["retry_payment"] != false
            || purchase["content"] != "unchecked"
            || purchase["submission"] != "unproven"
            || purchase["funding"] != "unverified"
            || purchase["orders"] != ids.len()
            || positions.len() != ids.len()
            || rows.len() > ids.len()
        {
            return None;
        }
        let mut unique = HashSet::with_capacity(rows.len());
        let mut payouts = Vec::with_capacity(rows.len());
        for row in rows {
            let [gross, fee, net, free, earned, since] = row.as_array()?.as_slice() else {
                return None;
            };
            let gross = gross.as_u64()?;
            let fee = fee.as_u64()?;
            let net = net.as_u64()?;
            let free = free.as_u64()?;
            let earned = earned.as_u64()?;
            let since = since.as_u64()?;
            if !(1..=1_000_000_000).contains(&gross)
                || fee != crate::book::fee(gross)
                || net.checked_add(fee)? != gross
                || free.checked_add(earned)? != net
                || since > day
                || !unique.insert((gross, free, since))
            {
                return None;
            }
            payouts.push([gross, fee, net, free, earned]);
        }
        let mut next = 0;
        let mut totals = [0_u64; 5];
        let mut paid = 0;
        for (i, pos) in positions.iter().enumerate() {
            if let Some(n) = pos.as_u64() {
                let j = usize::try_from(n).ok()?;
                let value = payouts.get(j)?;
                if j > next || value[0] != u64::from(self.amounts[i]) {
                    return None;
                }
                next += usize::from(j == next);
                for (sum, part) in totals.iter_mut().zip(value) {
                    *sum = sum.checked_add(*part)?;
                }
                paid += 1;
            } else if !pending(pos) {
                return None;
            }
        }
        let reported = if paid == ids.len() {
            "paid"
        } else {
            "not_paid"
        };
        if next != rows.len() || purchase["payment"] != reported {
            return None;
        }
        let status = json!({"reported":reported,"paid":paid,"orders":ids.len(),
            "sum":totals,"authority":false,"dispatch":false,"retry":false,"content":"unchecked",
            "submission":"unproven","funding":"unverified"});
        Some(Value::Array(vec![
            json!([page["revision"], ids.len(), next]),
            status,
            Value::Array(vec![
                self.arguments["ids"].take(),
                page["positions"].clone(),
                page["rows"].clone(),
            ]),
        ]))
    }
}

fn pending(v: &Value) -> bool {
    matches!(
        v.as_str(),
        Some(
            "offered"
                | "cancelled"
                | "ignored"
                | "open"
                | "doubted"
                | "disputed"
                | "refuted"
                | "lapsed"
        )
    )
}

pub(super) fn expand(table: &Value) -> Option<Value> {
    let [ids, positions, rows] = table.as_array()?.as_slice() else {
        return table.as_array()?.is_empty().then(|| json!([]));
    };
    let (ids, positions, rows) = (ids.as_array()?, positions.as_array()?, rows.as_array()?);
    if ids.len() > MAX
        || positions.len() != ids.len()
        || rows.len() > ids.len()
        || !rows.iter().all(|r| {
            r.as_array()
                .is_some_and(|a| a.len() == 6 && a.iter().all(Value::is_u64))
        })
    {
        return None;
    }
    let mut result = Vec::with_capacity(ids.len());
    for (id, p) in ids.iter().zip(positions) {
        if !word(id.as_str()?, 500) {
            return None;
        }
        let value = if pending(p) {
            p
        } else {
            rows.get(usize::try_from(p.as_u64()?).ok()?)?
        };
        result.push(Value::Array(vec![id.clone(), value.clone()]));
    }
    Some(Value::Array(result))
}

pub(super) fn project(
    review: Option<Review<'_>>,
    ticket: &Value,
    anchor: &Value,
    page: &Value,
) -> Value {
    review
        .and_then(|r| r.join(ticket, anchor, page))
        .unwrap_or_else(|| {
            json!([
                null,{"reported":"unknown","authority":false,"retry":false,"dispatch":false},[]
            ])
        })
}
