use super::market::IMAGE;
use crate::record::{digest, record};
use serde_json::{Value, json};

const LINKS: &str = "io.github.kimjooyoon/links";
const REMAINING: &str = "io.github.kimjooyoon/buyerRemaining";
const COLUMNS: [&str; 6] = ["gross", "fee", "net", "free", "earned", "day"];

pub(super) fn initialization() -> Value {
    let names = [
        "balance",
        "activity",
        "earnings",
        "earnings_changes",
        "phases",
        "receipts",
        "quotes",
        "ledger_head",
        "reads",
        "read",
        "quote",
        "buy",
    ];
    let mut catalog = json!({
        "href":"wtn:tools","method":"tools/list","params":{"_meta":{(LINKS):true}}
    });
    let mut start = catalog.clone();
    start["params"]["_meta"]["io.github.kimjooyoon/toolNames"] =
        json!(["balance", "quotes", "buy", "receipts"]);
    catalog["fields"] = json!([{
        "path":"/params/_meta/io.github.kimjooyoon~1toolNames",
        "type":"array","minItems":1,"uniqueItems":true,"items":{"enum":names}
    }]);
    let entry = json!({
        "buyer":{"remaining":0,"scope":"ledger","charge":["cost","stake"],"refill":false},
        "market":{"scope":"pinned_pair","review":"connection","retry_payment":false},
        "_links":{"start":start,"catalog":catalog}
    });
    json!({"jsonrpc":"2.0","id":0,"result":{
        "protocolVersion":"2025-11-25","serverInfo":{"name":"wtn","version":"0.1.0"},
        "capabilities":{"tools":{},"experimental":{(LINKS):entry}},
        "_meta":{(REMAINING):0}
    }})
}

fn size(value: &Value, n: usize) -> bool {
    value.as_object().is_some_and(|o| o.len() == n)
}

fn matching_ids(ids: &[Value], offers: &[Value], orders: &[&str]) -> bool {
    if ids.is_empty() || ids.len() > orders.len() || offers.len() > 32768 {
        return false;
    }
    let mut claimed = Vec::with_capacity(ids.len());
    for line in offers {
        let Some(line) = line.as_str() else {
            return false;
        };
        if line.starts_with('#') {
            continue;
        }
        let Some((id, _)) = line.strip_prefix("offer ").and_then(|s| s.split_once(' ')) else {
            return false;
        };
        if !orders.contains(&id) || claimed.contains(&id) {
            return false;
        }
        claimed.push(id);
    }
    claimed.len() == ids.len()
        && ids.iter().enumerate().all(|(i, id)| {
            id.as_str().is_some_and(|s| claimed.contains(&s)) && !ids[..i].contains(id)
        })
}

fn classify(page: &Value, args: &Value, revision: &str, orders: &[&str]) -> crate::Result<bool> {
    let ids = args["ids"].as_array().ok_or("receipt_ids")?;
    let terms = &args["purchase"];
    let offers = terms["offers"].as_array().ok_or("receipt_offers")?;
    if !size(args, 2)
        || !matching_ids(ids, offers, orders)
        || !digest(&terms["quote_id"])
        || !terms["free"].is_u64()
        || !(terms["v"] == 1 && size(terms, 4)
            || terms["v"] == 2 && size(terms, 5) && digest(&terms["approval"]))
    {
        return Err("receipt_arguments".into());
    }
    if !size(page, 6)
        || page["revision"] != revision
        || page["day"] != 0
        || !page["columns"]
            .as_array()
            .is_some_and(|v| v.iter().map(Value::as_str).eq(COLUMNS.map(Some)))
        || !page["rows"].as_array().is_some_and(Vec::is_empty)
        || !page["positions"]
            .as_array()
            .is_some_and(|p| p.len() == ids.len() && p.iter().all(|phase| phase == "offered"))
    {
        return Err("receipt_page".into());
    }
    let p = &page["purchase"];
    if p["v"] != terms["v"]
        || p["quote_id"] != terms["quote_id"]
        || p["orders"] != ids.len()
        || p["retry_payment"] != false
        || p["content"] != "unchecked"
        || p["submission"] != "unproven"
        || p["funding"] != "unverified"
    {
        return Err("receipt_binding".into());
    }
    match p["payment"].as_str() {
        Some("not_paid") if size(p, 8) => Ok(true),
        Some("unknown") if size(p, 9) && p["reason"] == "changed_terms" => Ok(false),
        _ => Err("receipt_outcome".into()),
    }
}

pub(super) fn outcomes(bytes: &[u8], sent: &[(usize, &Value)]) -> crate::Result<Vec<bool>> {
    if !(1..=8192).contains(&sent.len()) || bytes.len() > 8 << 20 {
        return Err("receipt_bounds".into());
    }
    let mut lines = bytes
        .strip_suffix(b"\n")
        .ok_or("receipt_partial")?
        .split(|&b| b == b'\n');
    if record(lines.next().ok_or("receipt_init")?)? != initialization() {
        return Err("receipt_initialize".into());
    }
    let revision = crate::hash(IMAGE);
    let orders: Vec<_> = std::str::from_utf8(IMAGE)?
        .lines()
        .filter_map(|s| s.strip_prefix("offer ")?.split_once(' ').map(|(id, _)| id))
        .collect();
    let mut previous = 0;
    let mut answers = Vec::with_capacity(sent.len());
    for &(ordinal, args) in sent {
        let id = ordinal
            .checked_add(1)
            .filter(|&i| i > previous)
            .ok_or("receipt_ordinal")?;
        let reply = record(lines.next().ok_or("receipt_missing")?)?;
        let result = &reply["result"];
        let page = &result["structuredContent"];
        if !size(&reply, 3) || reply["jsonrpc"] != "2.0" || reply["id"] != id || !size(result, 2) {
            return Err("receipt_rpc".into());
        }
        let [text] = result["content"]
            .as_array()
            .ok_or("receipt_content")?
            .as_slice()
        else {
            return Err("receipt_content".into());
        };
        if !size(text, 2)
            || text["type"] != "text"
            || text["text"].as_str() != Some(serde_json::to_string(page)?.as_str())
        {
            return Err("receipt_copy".into());
        }
        answers.push(classify(page, args, &revision, &orders)?);
        previous = id;
    }
    if lines.next().is_some() {
        return Err("receipt_extra".into());
    }
    Ok(answers)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn arguments(scoped: bool) -> Value {
        let terms = crate::hash(
            b"wtn quote v2\n0\noffer left buyer 21 maker\n# skipped\noffer right buyer 21 maker",
        );
        let approval = "a".repeat(64);
        let mut p = json!({"v":1,"quote_id":terms,"free":0,
            "offers":["offer left buyer 21 maker","# skipped","offer right buyer 21 maker"]});
        if scoped {
            p["v"] = json!(2);
            p["approval"] = json!(approval);
            p["quote_id"] = json!(crate::hash(
                json!(["wtn-route-v1", approval, terms])
                    .to_string()
                    .as_bytes()
            ));
            p["offers"].as_array_mut().unwrap().remove(1);
        }
        json!({"ids":["left","right"],"purchase":p})
    }

    fn mirror(row: &mut Value) {
        let text = row["result"]["structuredContent"].to_string();
        row["result"]["content"] = json!([{"type":"text","text":text}]);
    }

    fn reply(id: usize, args: &Value, changed: bool) -> Value {
        let mut p = json!({"v":args["purchase"]["v"],"orders":2,
            "quote_id":args["purchase"]["quote_id"],"payment":"not_paid",
            "retry_payment":false,"content":"unchecked","submission":"unproven","funding":"unverified"});
        if changed {
            p["payment"] = json!("unknown");
            p["reason"] = json!("changed_terms");
        }
        let mut row = json!({"jsonrpc":"2.0","id":id,"result":{"structuredContent":{
            "day":0,"revision":crate::hash(IMAGE),"positions":["offered","offered"],"rows":[],
            "columns":["gross","fee","net","free","earned","day"],"purchase":p
        }}});
        mirror(&mut row);
        row
    }

    fn wire(rows: &[Value]) -> Vec<u8> {
        let mut bytes = Vec::new();
        for row in rows {
            serde_json::to_writer(&mut bytes, row).unwrap();
            bytes.push(b'\n');
        }
        bytes
    }

    #[test]
    fn sparse_ordinals_keep_both_versions_in_call_order() {
        let a = arguments(false);
        let b = arguments(true);
        let mut rows = [initialization(), reply(3, &a, false), reply(10, &b, true)];
        let sent = [(2, &a), (9, &b)];
        let bytes = wire(&rows);
        assert_eq!(outcomes(&bytes, &sent).unwrap(), [true, false]);
        assert!(outcomes(&bytes, &[(2, &b), (9, &a)]).is_err());
        assert!(outcomes(&bytes, &[(2, &a), (usize::MAX, &b)]).is_err());
        rows.swap(1, 2);
        assert!(outcomes(&wire(&rows), &sent).is_err());
        rows.swap(1, 2);
        rows[2]["id"] = json!(3);
        assert!(outcomes(&wire(&rows), &[(2, &a), (2, &b)]).is_err());
    }

    #[test]
    fn initialization_requires_a_pinned_zero_budget_ledger_buyer() {
        let a = arguments(false);
        let good = reply(1, &a, false);
        for (path, value) in [
            ("/id", json!(1)),
            ("/jsonrpc", json!("1.0")),
            ("/result/protocolVersion", json!("2026-07-28")),
            ("/result/serverInfo/name", json!("foreign")),
            (
                "/result/_meta/io.github.kimjooyoon~1buyerRemaining",
                json!(1),
            ),
        ] {
            let mut init = initialization();
            *init.pointer_mut(path).unwrap() = value;
            assert!(outcomes(&wire(&[init, good.clone()]), &[(0, &a)]).is_err());
        }
        for (path, value) in [
            ("/market/scope", json!("unpinned")),
            ("/market/review", json!("other")),
            ("/market/retry_payment", json!(true)),
            ("/buyer/scope", json!("process")),
            ("/buyer/refill", json!(true)),
        ] {
            let mut init = initialization();
            let entry = &mut init["result"]["capabilities"]["experimental"][LINKS];
            *entry.pointer_mut(path).unwrap() = value;
            assert!(outcomes(&wire(&[init, good.clone()]), &[(0, &a)]).is_err());
        }
    }

    #[test]
    fn neither_payment_nor_incomplete_or_unrelated_evidence_is_a_terms_result() {
        let a = arguments(false);
        let b = arguments(true);
        for (path, value) in [
            ("/purchase/payment", json!("paid")),
            ("/purchase/payment", json!("unknown")),
            ("/purchase/v", json!(2)),
            ("/purchase/quote_id", json!("d".repeat(64))),
            ("/purchase/retry_payment", json!(true)),
            ("/purchase/orders", json!(1)),
            ("/purchase/content", json!("verified")),
            ("/purchase/submission", json!("proven")),
            ("/purchase/funding", json!("verified")),
            ("/positions", json!(["offered"])),
            ("/positions/1", Value::Null),
            ("/positions/1", json!(0)),
            ("/positions/1", json!("paid")),
            ("/rows", json!([[21, 2, 19, 0, 19, 0]])),
            ("/columns/1", json!("net")),
            ("/day", json!(1)),
        ] {
            let mut row = reply(1, &a, false);
            *row["result"]["structuredContent"]
                .pointer_mut(path)
                .unwrap() = value;
            mirror(&mut row);
            assert!(
                outcomes(&wire(&[initialization(), row]), &[(0, &a)]).is_err(),
                "{path}"
            );
        }
        for reason in [
            "market_unverified",
            "order_mismatch",
            "identity_required",
            "",
        ] {
            let mut row = reply(1, &b, true);
            row["result"]["structuredContent"]["purchase"]["reason"] = json!(reason);
            mirror(&mut row);
            assert!(outcomes(&wire(&[initialization(), row]), &[(0, &b)]).is_err());
        }
        let good = wire(&[initialization(), reply(1, &a, false)]);
        for ids in [
            json!(["left"]),
            json!(["left", "left"]),
            json!(["left", "middle"]),
            json!(["left", "alien"]),
        ] {
            let mut wrong = a.clone();
            wrong["ids"] = ids;
            assert!(outcomes(&good, &[(0, &wrong)]).is_err());
        }
    }

    #[test]
    fn a_shared_but_foreign_revision_also_fails() {
        let a = arguments(false);
        let b = arguments(true);
        let mut rows = [initialization(), reply(1, &a, false), reply(2, &b, true)];
        for i in [2, 1] {
            rows[i]["result"]["structuredContent"]["revision"] = json!("e".repeat(64));
            mirror(&mut rows[i]);
            assert!(outcomes(&wire(&rows), &[(0, &a), (1, &b)]).is_err());
        }
    }

    #[test]
    fn reject_partial_duplicate_or_contradictory_responses() {
        let a = arguments(false);
        let sent = [(0, &a)];
        let good = reply(1, &a, false);
        let bytes = wire(&[initialization(), good.clone()]);
        let reject = |bytes: &[u8]| assert!(outcomes(bytes, &sent).is_err());
        reject(&wire(&[initialization()]));
        reject(&wire(&[initialization(), good.clone(), good.clone()]));
        reject(&bytes[..bytes.len() - 1]);
        reject(&bytes[..bytes.len() - 2]);
        let text = std::str::from_utf8(&bytes).unwrap();
        for key in [r#""id":1"#, r#""orders":2"#, r#""payment":"not_paid""#] {
            let changed = text.replace(key, &format!("{key},{key}"));
            assert_ne!(text, changed);
            reject(changed.as_bytes());
        }
        for (parent, key, value) in [
            ("", "error", json!({"code":-32031})),
            ("", "jsonrpc", json!("1.0")),
            ("", "id", json!("1")),
            ("/result", "isError", json!(true)),
            ("/result", "content", json!([])),
            ("/result/content/0", "text", json!("{}")),
            ("/result/structuredContent", "next_cursor", Value::Null),
            (
                "/result/structuredContent/purchase",
                "reason",
                json!("changed_terms"),
            ),
        ] {
            let mut row = good.clone();
            row.pointer_mut(parent).unwrap()[key] = value;
            if parent.starts_with("/result/structuredContent") {
                mirror(&mut row);
            }
            reject(&wire(&[initialization(), row]));
        }
    }
}
