use serde_json::{Value, json};

pub(super) fn ticket(record: &Value) -> crate::Result<Option<Value>> {
    let [host, approved, arguments, ..] = record.as_array().ok_or("ticket_record")?.as_slice()
    else {
        return Err("ticket_record".into());
    };
    let Some(review) = wtn_zyme::recovery::Review::compile(host, approved) else {
        return Ok(None);
    };
    let saved = review.ticket();
    let read = review
        .resume(&saved, &json!(["buy", "unknown", null]))
        .ok_or("ticket_resume")?;
    if !read.as_object().is_some_and(|o| o.len() == 2)
        || read["name"] != "receipts"
        || &read["arguments"] != arguments
    {
        return Err("ticket_receipts".into());
    }
    Ok(Some(saved))
}

pub(super) fn baseline(record: &Value) -> crate::Result<Value> {
    let host = record.get(0).ok_or("ticket_host")?;
    let [market, actor] = host.as_array().ok_or("ticket_host")?.as_slice() else {
        return Err("ticket_host".into());
    };
    let pin = market.as_str().ok_or("ticket_market")?;
    let who = actor.as_str().ok_or("ticket_actor")?;
    if pin.len() != 64
        || !pin
            .bytes()
            .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase())
        || !(1..=100).contains(&who.len())
        || !who
            .bytes()
            .all(|c| c.is_ascii_graphic() && !matches!(c, b'#' | b'"'))
    {
        return Err("ticket_host".into());
    }
    let arguments = record.get(2).ok_or("ticket_arguments")?;
    let ids = arguments["ids"]
        .as_array()
        .filter(|ids| (1..=256).contains(&ids.len()))
        .ok_or("ticket_ids")?;
    if !arguments.as_object().is_some_and(|o| o.len() == 2) || !arguments["purchase"].is_object() {
        return Err("ticket_scope".into());
    }
    let body = serde_json::to_vec(&("zyme.recovery.1", host, "buy", arguments))?;
    if body.len() > (1 << 20) - 4096 {
        return Err("ticket_size".into());
    }
    Ok(json!([1, "buy", crate::hash(&body), ids.len()]))
}

#[test]
fn both_quote_versions_resume_only_the_bound_read() -> crate::Result<()> {
    let rows = super::cases::cases(2, 0)?;
    assert_eq!(rows.len(), 6);
    for group in rows.as_chunks::<3>().0 {
        let valid = &group[0];
        let mut input = json!([valid[0], valid[1], valid[2]]);
        let saved = baseline(&input)?;
        assert_eq!(ticket(&input)?, Some(saved.clone()));
        assert_eq!(ticket(valid)?, Some(saved.clone()));
        for rejected in &group[1..] {
            assert_eq!(ticket(rejected)?, None);
        }
        let mut reordered = input.clone();
        reordered[2]["ids"].as_array_mut().unwrap().reverse();
        assert!(ticket(&reordered).is_err());
        let mut extra = input.clone();
        extra[2]["retry"] = json!(false);
        assert!(ticket(&extra).is_err());
        input[1] = Value::Null;
        assert_eq!(ticket(&input)?, None);
        assert_eq!(baseline(&input)?, saved);
    }
    Ok(())
}

#[test]
fn market_changes_reseal_and_non_receipt_recovery_fails() -> crate::Result<()> {
    let rows = super::cases::cases(2, 0)?;
    let before = &rows[0];
    let mut input = json!([before[0], before[1], before[2]]);
    input[0][0] = json!(crate::hash(b"other synthetic market"));
    let moved = baseline(&input)?;
    assert_ne!(moved, baseline(before)?);
    assert_eq!(ticket(&input)?, Some(moved));
    input[1] = json!(["commit_exact", ["left"], 21]);
    assert!(ticket(&input).is_err());
    input[0][0] = Value::Null;
    assert!(baseline(&input).is_err());
    assert_eq!(ticket(&input)?, None);
    Ok(())
}
