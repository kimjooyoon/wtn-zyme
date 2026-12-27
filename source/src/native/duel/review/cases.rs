use crate::hash;
use serde_json::{Value, json};

pub(super) fn cases(count: usize, salt: u64) -> crate::Result<Vec<Value>> {
    if !(1..=4096).contains(&count) {
        return Err("recovery_case_count".into());
    }
    let host = json!([hash(b""), "buyer"]);
    let approval = "a".repeat(64);
    let mut rows = Vec::with_capacity(3 * count);
    for index in 0..count {
        let skipped = format!("# unavailable {salt} {index}");
        let offers = [
            "offer left buyer 21 maker",
            skipped.as_str(),
            "offer middle buyer 40 peer",
            "offer right buyer 21 maker",
        ];
        let terms = hash(format!("wtn quote v2\n4\n{}", offers.join("\n")).as_bytes());
        let mut quote = json!({
            "payer":"buyer","offers":offers,"cost":82,"refused":null,
            "shortfall":0,"spend":{"free":4,"earned":78}
        });
        let mut purchase = json!({"v":1,"free":4});
        let id = if index.is_multiple_of(2) {
            terms
        } else {
            quote["approval"] = json!(approval);
            purchase["v"] = 2.into();
            purchase["approval"] = json!(approval);
            hash(&serde_json::to_vec(&("wtn-route-v1", &approval, terms))?)
        };
        quote["quote_id"] = json!(id);
        purchase["quote_id"] = Value::String(id);
        purchase["offers"] = json!(offers);
        let args = json!({"ids":["left","middle","right"],"purchase":purchase});
        let seal = hash(&serde_json::to_vec(&(
            "zyme.recovery.1",
            &host,
            "buy",
            &args,
        ))?);

        let mut valid = json!([host, ["buy", quote], args, null]);
        let mut omitted = valid.clone();
        let mut resplit = valid.clone();
        valid[3] = json!([1, "buy", seal, 3]);
        let orders = json!([offers[0], offers[2], offers[3]]);
        omitted[1][1]["offers"] = orders.clone();
        omitted[2]["purchase"]["offers"] = orders;
        resplit[1][1]["spend"] = json!({"free":3,"earned":79});
        resplit[2]["purchase"]["free"] = 3.into();
        rows.extend([valid, omitted, resplit]);
    }
    Ok(rows)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    fn reviewed(p: &Value) -> String {
        let mut data = format!("wtn quote v2\n{}", p["free"]);
        for offer in p["offers"].as_array().unwrap() {
            data.push('\n');
            data.push_str(offer.as_str().unwrap());
        }
        let terms = hash(data.as_bytes());
        match p.get("approval") {
            Some(scope) => hash(json!(["wtn-route-v1", scope, terms]).to_string().as_bytes()),
            None => terms,
        }
    }

    #[test]
    fn distinct_tickets_and_quotes_across_groups_versions_and_salts() {
        let mut seals = BTreeSet::new();
        let mut ids = BTreeSet::new();
        for salt in [0, u64::MAX] {
            let rows = cases(64, salt).unwrap();
            assert_eq!(rows.len(), 192);
            for (i, group) in rows.as_chunks::<3>().0.iter().enumerate() {
                let valid = &group[0];
                let p = &valid[2]["purchase"];
                assert_eq!(valid[0], json!([hash(b""), "buyer"]));
                assert_eq!(p["v"], 1 + i % 2);
                let q = &valid[1][1];
                assert_eq!(q.get("approval"), p.get("approval"));
                assert_eq!(q["offers"], p["offers"]);
                assert_eq!(q["quote_id"], p["quote_id"]);
                if i.is_multiple_of(2) {
                    assert!(p.get("approval").is_none());
                } else {
                    assert_eq!(p["approval"], "a".repeat(64));
                    let mut unscoped = p.clone();
                    unscoped.as_object_mut().unwrap().remove("approval");
                    unscoped["v"] = 1.into();
                    assert_ne!(p["quote_id"], reviewed(&unscoped));
                }
                assert_eq!(p["offers"][1], format!("# unavailable {salt} {i}"));
                assert_eq!(p["quote_id"], reviewed(p));
                let seal = hash(
                    json!(["zyme.recovery.1", valid[0], "buy", valid[2]])
                        .to_string()
                        .as_bytes(),
                );
                assert_eq!(valid[3], json!([1, "buy", seal, 3]));
                assert!(seals.insert(seal));
                assert!(ids.insert(p["quote_id"].as_str().unwrap().to_owned()));
            }
        }
        assert_eq!((ids.len(), seals.len()), (128, 128));
    }

    #[test]
    fn altered_reviews_and_receipts_retain_the_original_quote() {
        let rows = cases(2, 97).unwrap();
        for group in rows.as_chunks::<3>().0 {
            let original = &group[0][2]["purchase"];
            for row in &group[1..] {
                let q = &row[1][1];
                let p = &row[2]["purchase"];
                assert_eq!(row[1][0], "buy");
                assert_eq!(row[2]["ids"], json!(["left", "middle", "right"]));
                assert_eq!(q.get("approval"), original.get("approval"));
                assert_eq!(p.get("approval"), original.get("approval"));
                assert_eq!(q["quote_id"], original["quote_id"]);
                assert_eq!(p["quote_id"], original["quote_id"]);
                assert_eq!(p["offers"], q["offers"]);
                assert_eq!(p["free"], q["spend"]["free"]);
                assert_ne!(p["quote_id"], reviewed(p));
                assert!(row[3].is_null());
            }
            let offers = &original["offers"];
            assert_eq!(
                group[1][1][1]["offers"],
                json!([offers[0], offers[2], offers[3]])
            );
            assert_eq!(group[1][2]["purchase"]["free"], 4);
            assert_eq!(group[2][1][1]["spend"], json!({"free":3,"earned":79}));
            assert_eq!(group[2][2]["purchase"]["offers"], *offers);
        }
    }

    #[test]
    fn count_is_checked_before_allocation() {
        for n in [0, 4097, usize::MAX] {
            assert!(cases(n, 0).is_err());
        }
    }
}
