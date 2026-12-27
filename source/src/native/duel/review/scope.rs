use crate::hash;
use serde_json::Value;

fn fields(v: &Value, count: usize) -> bool {
    v.as_object().is_some_and(|m| m.len() == count)
}

fn decimal(s: &str) -> Option<u64> {
    if s.len() > 20 || (s.len() > 1 && s.starts_with('0')) || !s.bytes().all(|b| b.is_ascii_digit())
    {
        return None;
    }
    s.parse().ok()
}

fn skipped(line: &Value, version: u64) -> Option<()> {
    let rest = line.as_str()?.strip_prefix("# unavailable ")?;
    let (salt, index) = rest.split_once(' ')?;
    decimal(salt)?;
    let i = decimal(index)?;
    (i < 4096 && version == 1 + i % 2).then_some(())
}

fn orders(offers: &Value, version: u64, free: u64) -> Option<()> {
    let (left, middle, right) = match offers.as_array()?.as_slice() {
        [l, m, r] if free == 4 => (l, m, r),
        [l, skip, m, r] => {
            skipped(skip, version)?;
            (l, m, r)
        }
        _ => return None,
    };
    (left == "offer left buyer 21 maker"
        && middle == "offer middle buyer 40 peer"
        && right == "offer right buyer 21 maker")
        .then_some(())
}

pub(super) fn verify(row: &Value) -> crate::Result<()> {
    let [host, buy, args] = row.as_array().ok_or("scope_row")?.as_slice() else {
        return Err("scope_row".into());
    };
    let [market, actor] = host.as_array().ok_or("scope_host")?.as_slice() else {
        return Err("scope_host".into());
    };
    if market != hash(b"").as_str() || actor != "buyer" {
        return Err("scope_host".into());
    }
    let [op, q] = buy.as_array().ok_or("scope_buy")?.as_slice() else {
        return Err("scope_buy".into());
    };
    if op != "buy"
        || q["payer"] != "buyer"
        || q["cost"].as_u64() != Some(82)
        || q.get("refused") != Some(&Value::Null)
        || q["shortfall"].as_u64() != Some(0)
    {
        return Err("scope_quote".into());
    }
    let [left, middle, right] = args["ids"].as_array().ok_or("scope_ids")?.as_slice() else {
        return Err("scope_ids".into());
    };
    if !fields(args, 2) || left != "left" || middle != "middle" || right != "right" {
        return Err("scope_ids".into());
    }
    let p = &args["purchase"];
    let v = p["v"].as_u64().ok_or("scope_version")?;
    match (v, q.get("approval"), p.get("approval")) {
        (1, None, None) if fields(q, 7) && fields(p, 4) => {}
        (2, Some(a), Some(b))
            if fields(q, 8)
                && fields(p, 5)
                && a == b
                && a.as_str().is_some_and(|s| s.as_bytes() == [b'a'; 64]) => {}
        _ => return Err("scope_approval".into()),
    }
    let id = q["quote_id"].as_str().ok_or("scope_id")?;
    if id.len() != 64
        || !id.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
        || p["quote_id"] != id
    {
        return Err("scope_id".into());
    }
    let spend = &q["spend"];
    let free = p["free"].as_u64().ok_or("scope_free")?;
    if !fields(spend, 2)
        || !matches!(free, 3 | 4)
        || spend["free"].as_u64() != Some(free)
        || spend["earned"].as_u64() != Some(82 - free)
    {
        return Err("scope_spend".into());
    }
    if orders(&q["offers"], v, free).is_none() || q["offers"] != p["offers"] {
        return Err("scope_offers".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn sample(v: u64) -> Value {
        let offers = [
            "offer left buyer 21 maker",
            if v == 1 {
                "# unavailable 0 0"
            } else {
                "# unavailable 18446744073709551615 4095"
            },
            "offer middle buyer 40 peer",
            "offer right buyer 21 maker",
        ];
        let id = "0".repeat(64);
        let mut q = json!({
            "payer":"buyer","offers":offers,"cost":82,"shortfall":0,"refused":null,
            "spend":{"free":4,"earned":78},"quote_id":id
        });
        let mut p = json!({"v":v,"free":4,"offers":offers,"quote_id":id});
        if v == 2 {
            q["approval"] = json!("a".repeat(64));
            p["approval"] = q["approval"].clone();
        }
        json!([[hash(b""),"buyer"],["buy",q],{"ids":["left","middle","right"],"purchase":p}])
    }

    fn resplit(row: &mut Value) {
        row[1][1]["spend"] = json!({"free":3,"earned":79});
        row[2]["purchase"]["free"] = json!(3);
    }

    #[test]
    fn three_shapes_per_version_leave_the_digest_opaque() {
        for v in [1, 2] {
            let mut row = sample(v);
            verify(&row).unwrap();
            let mut split = row.clone();
            resplit(&mut split);
            verify(&split).unwrap();
            for path in ["/1/1/offers", "/2/purchase/offers"] {
                row.pointer_mut(path)
                    .unwrap()
                    .as_array_mut()
                    .unwrap()
                    .remove(1);
            }
            verify(&row).unwrap();
            resplit(&mut row);
            assert!(verify(&row).is_err());
        }
    }

    #[test]
    fn no_unbound_fields_or_implicit_nulls() {
        for v in [1, 2] {
            let original = sample(v);
            for path in ["", "/0", "/1", "/2/ids"] {
                let mut row = original.clone();
                row.pointer_mut(path)
                    .unwrap()
                    .as_array_mut()
                    .unwrap()
                    .push(Value::Null);
                assert!(verify(&row).is_err(), "{path}");
            }
            for path in ["/1/1", "/1/1/spend", "/2", "/2/purchase"] {
                let mut row = original.clone();
                row.pointer_mut(path).unwrap()["extra"] = Value::Null;
                assert!(verify(&row).is_err(), "{path}");
                let keys = original.pointer(path).unwrap().as_object().unwrap().keys();
                for key in keys {
                    let mut bad = row.clone();
                    bad.pointer_mut(path)
                        .unwrap()
                        .as_object_mut()
                        .unwrap()
                        .remove(key);
                    assert!(verify(&bad).is_err(), "{path}/{key}");
                }
            }
        }
    }

    #[test]
    fn reject_single_field_drift() {
        for (path, value) in [
            ("/0/0", json!(hash(b"other"))),
            ("/0/1", json!("seller")),
            ("/1/0", json!("buy_again")),
            ("/1/1/payer", json!("maker")),
            ("/1/1/cost", json!(82.0)),
            ("/1/1/shortfall", json!(1)),
            ("/1/1/refused", json!(false)),
            ("/1/1/spend/free", json!(3)),
            ("/1/1/spend/earned", json!(79)),
            ("/1/1/approval", json!("b".repeat(64))),
            ("/2/ids", json!(["left", "right", "middle"])),
            ("/2/ids/1", json!("left")),
            ("/2/purchase/v", json!(1)),
            ("/2/purchase/free", json!(u64::MAX)),
            ("/2/purchase/quote_id", json!("b".repeat(64))),
            ("/2/purchase/offers/1", json!("# unavailable 0 1")),
        ] {
            let mut row = sample(2);
            *row.pointer_mut(path).unwrap() = value;
            assert!(verify(&row).is_err(), "{path}");
        }
    }

    #[test]
    fn matching_changes_must_still_fit_the_fixture() {
        for (key, value) in [
            ("approval", json!("b".repeat(64))),
            ("quote_id", json!("F".repeat(64))),
            ("quote_id", json!("0".repeat(63))),
            ("offers/0", json!("offer left buyer 22 maker")),
            ("offers/2", json!("offer middle buyer 40 maker")),
            ("offers/3", json!("offer right buyer 21 maker proof")),
            ("offers/1", json!("# unavailable 0 2")),
            ("offers/1", json!("# unavailable 0 4097")),
            ("offers/1", json!("# unavailable 18446744073709551616 1")),
            ("offers/1", json!("# unavailable 0 01")),
            ("offers/1", json!("# unavailable +0 1")),
            ("offers/1", json!("# unavailable 1 1\n")),
        ] {
            let mut row = sample(2);
            for base in ["/1/1", "/2/purchase"] {
                *row.pointer_mut(&format!("{base}/{key}")).unwrap() = value.clone();
            }
            assert!(verify(&row).is_err(), "{key}");
        }
    }
}
