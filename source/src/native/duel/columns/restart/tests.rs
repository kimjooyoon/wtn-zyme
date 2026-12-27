use super::*;

fn example() -> Reopened {
    let head = b"deposit buyer 100\n";
    let image = [head.as_slice(), b"a\nbb\nc\n"].concat();
    Reopened {
        prefix: head.len(),
        reads: [image.clone(), image.clone()],
        image,
        source: json!({"revision":[hash(head),hash(b"next")],"receipt_query":hash(b"query"),"reopen":[hash(b"accepted"),hash(b"accepted")]}),
    }
}

#[test]
fn every_cut_is_bound_to_exactly_one_group_and_four_replies() -> Result<()> {
    let data = example();
    let mut jobs = vec![];
    let cuts = frames::append(&mut jobs, &data)?;
    assert_eq!(cuts, 41 + data.image.len());
    let witness = refinement::prove(&jobs, &data)?;
    assert_eq!(witness[0], cuts);
    assert_eq!(witness[1], 5 * cuts);
    let index = jobs.iter().position(|j| j["op"] == "crash_group").unwrap();
    jobs.insert(index, jobs[index].clone());
    assert_eq!(
        refinement::prove(&jobs, &data).unwrap_err().to_string(),
        "restart_repeated_cut"
    );
    jobs.drain(index..index + 2);
    assert_eq!(
        refinement::prove(&jobs, &data).unwrap_err().to_string(),
        "restart_missing_cut"
    );
    Ok(())
}

#[test]
fn restored_controls_reject_repeated_effects_forged_cursors_and_short_envelopes() -> Result<()> {
    use wtn_zyme::Agent;
    let mut data = example();
    let mut jobs = vec![];
    frames::append(&mut jobs, &data)?;
    let source = feedback::append(&mut jobs, &data)?;
    assert_eq!(source["prefixes"], 7);
    let mut refused = 0;
    for j in jobs {
        let input = json!([[j["op"], j["args"]]]);
        let output = Agent::stream_bundle(&serde_json::to_vec(&(71, &input))?);
        let expected = if j["valid"] == true {
            Some(serde_json::to_vec(
                &json!([71,1,[[{"authority":"none","dispatch":false,"preview":j["want"]}]]]),
            )?)
        } else {
            refused += 1;
            None
        };
        assert_eq!(output, expected, "{}", j["op"]);
        let compact = Agent::column_frame(&input).unwrap();
        let indexed = Agent::indexed_frame(&input).unwrap();
        for frame in [compact, indexed] {
            assert_eq!(
                Agent::stream_columns(&serde_json::to_vec(&frame)?),
                expected,
                "{}",
                j["op"]
            );
        }
    }
    assert_eq!(refused, 11);
    data.image[1] ^= 1;
    assert!(feedback::append(&mut vec![], &data).is_err());
    Ok(())
}

#[test]
fn evidence_requires_the_matching_graph_and_cannot_license_effects() -> Result<()> {
    use crate::native::duel::columns;
    use columns::{bindings, heap, resident, schedule};
    let mut g = json!({"files":{}});
    for name in [
        columns::ACCESS_FILE,
        resident::FILE,
        heap::FILE,
        bindings::FILE,
        schedule::FILE,
    ] {
        g["files"][name] = json!(1);
    }
    let mut v = json!({"raw":{"columns":[0,0,0,{},[],["heap"],{},[]]}});
    columns::version(&g, &v)?;
    g["files"][FILE] = json!(1);
    assert!(columns::version(&g, &v).is_err());
    let good = json!({"proof":hash(PROOF.1),"power_loss":false,"dispatch":false,
        "reference":{"retry_payment":false}});
    v["raw"]["columns"]
        .as_array_mut()
        .unwrap()
        .push(good.clone());
    columns::version(&g, &v)?;
    g["files"].as_object_mut().unwrap().remove(FILE);
    assert!(columns::version(&g, &v).is_err());
    let prior = design("a", &good)?;
    assert_ne!(design("b", &good)?, prior);
    for ptr in [
        "/proof",
        "/power_loss",
        "/dispatch",
        "/reference/retry_payment",
    ] {
        let mut bad = good.clone();
        *bad.pointer_mut(ptr).unwrap() = Value::Bool(true);
        assert!(design("a", &bad).is_err());
    }
    Ok(())
}
