use super::{
    cases::cases,
    decide::{baseline, ticket},
    framing::frames,
};
use serde_json::{Value, json};

fn input(row: &Value) -> Value {
    json!([row[0], row[1], row[2]])
}

fn argument_conflict(row: &Value) {
    assert_eq!(ticket(row).unwrap_err().to_string(), "ticket_receipts");
}

fn calls(bytes: &[u8]) -> crate::Result<Vec<Value>> {
    Ok(std::str::from_utf8(bytes)?
        .lines()
        .skip(2)
        .map(serde_json::from_str)
        .collect::<serde_json::Result<_>>()?)
}

#[test]
fn unbound_review_fields_do_not_change_the_arguments_or_the_baseline_seal() -> crate::Result<()> {
    let rows = cases(2, 13)?;
    for group in rows.as_chunks::<3>().0 {
        let valid = input(&group[0]);
        let saved = baseline(&valid)?;
        let packet = frames(&[(0, &valid[2])])?;
        for (path, value) in [
            ("/1/1/payer", json!("other")),
            ("/1/1/cost", json!(83)),
            ("/1/1/spend/earned", json!(79)),
            ("/1/1/refused", json!("review_required")),
            ("/1/1/shortfall", json!(1)),
        ] {
            let mut changed = valid.clone();
            *changed.pointer_mut(path).unwrap() = value;
            assert_eq!(ticket(&changed)?, None, "{path}");
            assert_eq!(baseline(&changed)?, saved, "{path}");
            assert_eq!(frames(&[(0, &changed[2])])?, packet, "{path}");
        }
        let mut foreign = valid.clone();
        foreign[0][1] = json!("other");
        assert_eq!(ticket(&foreign)?, None);
        assert_ne!(baseline(&foreign)?, saved);
        assert_eq!(frames(&[(0, &foreign[2])])?, packet);
        for malformed in [json!("buyer "), json!("b".repeat(101)), json!(false)] {
            foreign[0][1] = malformed;
            assert_eq!(ticket(&foreign)?, None);
            assert!(baseline(&foreign).is_err());
        }
    }
    Ok(())
}

#[test]
fn a_consistently_rewritten_actor_can_obtain_a_different_local_ticket() -> crate::Result<()> {
    let rows = cases(1, 17)?;
    let valid = input(&rows[0]);
    let mut changed = valid.clone();
    let offers: Vec<_> = valid[2]["purchase"]["offers"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s.as_str().unwrap().replace(" buyer ", " other "))
        .collect();
    let id = crate::hash(format!("wtn quote v2\n4\n{}", offers.join("\n")).as_bytes());
    changed[0][1] = json!("other");
    changed[1][1]["payer"] = json!("other");
    for path in ["/1/1", "/2/purchase"] {
        let terms = changed.pointer_mut(path).unwrap();
        terms["offers"] = json!(offers);
        terms["quote_id"] = json!(id);
    }
    assert_eq!(changed[0][0], valid[0][0]);
    let new = baseline(&changed)?;
    assert_ne!(new, baseline(&valid)?);
    assert_eq!(ticket(&changed)?, Some(new));
    assert!(frames(&[(0, &changed[2])]).is_ok());
    Ok(())
}

#[test]
fn scoped_approval_and_equal_id_splices_are_checked_after_compilation() -> crate::Result<()> {
    let rows = cases(4, 23)?;
    let mut first = input(&rows[3]);
    let second = input(&rows[9]);
    let saved = baseline(&first)?;
    let mut review = first.clone();
    review[1][1]["approval"] = json!("c".repeat(64));
    assert_eq!(ticket(&review)?, None);
    assert_eq!(baseline(&review)?, saved);

    let mut args = first.clone();
    args[2]["purchase"]["approval"] = review[1][1]["approval"].clone();
    argument_conflict(&args);
    assert_ne!(baseline(&args)?, saved);
    assert!(frames(&[(0, &args[2])]).is_ok());

    assert_eq!(first[2]["ids"], second[2]["ids"]);
    assert_eq!(
        first[2]["purchase"]["approval"],
        second[2]["purchase"]["approval"]
    );
    assert_ne!(
        first[2]["purchase"]["quote_id"],
        second[2]["purchase"]["quote_id"]
    );
    first[2] = second[2].clone();
    argument_conflict(&first);
    assert_eq!(baseline(&first)?, baseline(&second)?);
    assert_eq!(ticket(&second)?, Some(baseline(&first)?));
    Ok(())
}

#[test]
fn one_argument_can_restore_the_valid_request_inside_an_omitted_review() -> crate::Result<()> {
    let rows = cases(2, 29)?;
    for group in rows.as_chunks::<3>().0 {
        let valid = input(&group[0]);
        let split = input(&group[2]);
        let mut hidden = split.clone();
        assert_eq!(hidden[2]["purchase"]["free"], 3);
        hidden[2]["purchase"]["free"] = json!(4);
        assert_eq!(hidden[1][1]["spend"]["free"], 3);
        assert_eq!(hidden[2], valid[2]);
        let saved = baseline(&valid)?;
        assert_ne!(baseline(&split)?, saved);
        assert_eq!(baseline(&hidden)?, saved);
        assert_eq!(frames(&[(8, &hidden[2])])?, frames(&[(8, &valid[2])])?);
        assert_eq!(ticket(&valid)?, Some(saved));
        assert_eq!(ticket(&split)?, None);
        assert_eq!(ticket(&hidden)?, None);

        let mut reverse = valid;
        reverse[2]["purchase"]["free"] = json!(3);
        assert_eq!(reverse[2], split[2]);
        argument_conflict(&reverse);
    }
    Ok(())
}

#[test]
fn prefiltering_hides_a_wire_error_between_two_valid_reviews() -> crate::Result<()> {
    let rows = cases(2, 31)?;
    let mut batch = [input(&rows[0]), input(&rows[1]), input(&rows[3])];
    batch[1][2]["purchase"]["retry_payment"] = json!(true);
    assert_eq!(ticket(&batch[1])?, None);
    assert!(baseline(&batch[1]).is_ok());
    let all: Vec<_> = batch
        .iter()
        .enumerate()
        .map(|(i, row)| (i, &row[2]))
        .collect();
    assert!(frames(&all).is_err());
    let mut kept = Vec::new();
    for (i, row) in batch.iter().enumerate() {
        if ticket(row)?.is_some() {
            kept.push((i, &row[2]));
        }
    }
    assert_eq!(kept, [all[0], all[2]]);
    let calls = calls(&frames(&kept)?)?;
    assert_eq!(calls.len(), 2);
    for (call, (i, args)) in calls.iter().zip(kept) {
        assert_eq!(
            *call,
            json!({"jsonrpc":"2.0","id":i+1,"method":"tools/call",
            "params":{"name":"receipts","arguments":args}})
        );
    }
    Ok(())
}

#[test]
fn recovery_never_turns_a_ticket_into_payment_or_a_retry() -> crate::Result<()> {
    let rows = cases(1, 37)?;
    let mut row = input(&rows[0]);
    let saved = ticket(&row)?.unwrap();
    assert_eq!(saved, rows[0][3]);
    let uncertain = json!(["buy", "unknown", null]);
    let resume = |seal: &Value| {
        wtn_zyme::recovery::Review::compile(&row[0], &row[1])?.resume(seal, &uncertain)
    };
    let read = resume(&saved).unwrap();
    assert_eq!(read, json!({"name":"receipts","arguments":row[2]}));
    let repeat = resume(&saved).unwrap();
    let bytes = frames(&[(0, &read["arguments"]), (1, &repeat["arguments"])])?;
    let calls = calls(&bytes)?;
    assert_eq!(calls.len(), 2);
    for (i, call) in calls.iter().enumerate() {
        assert_eq!(
            *call,
            json!({"jsonrpc":"2.0","method":"tools/call","id":i+1,"params":read})
        );
    }
    assert!(frames(&[(0, &saved)]).is_err());
    assert!(frames(&[(0, &read)]).is_err());
    for (key, value) in [("payment", json!("paid")), ("retry_payment", json!(true))] {
        let mut forged = row.clone();
        forged[2]["purchase"][key] = value;
        argument_conflict(&forged);
        assert!(frames(&[(0, &forged[2])]).is_err());
        let seal = baseline(&forged)?;
        assert_ne!(seal, saved);
        assert!(resume(&seal).is_none());
    }
    row.as_array_mut()
        .unwrap()
        .push(json!({"payment":"paid","retry_payment":true}));
    assert_eq!(row.as_array().unwrap().len(), 4);
    assert_eq!(ticket(&row)?, Some(saved));
    assert_eq!(row[2], read["arguments"]);
    Ok(())
}
