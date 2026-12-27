use super::*;

fn fixture() -> Result<(Value, Value)> {
    let mut base = Vec::new();
    let mut extra = Vec::new();
    for subject in scale::SUBJECTS {
        let t = Task::new(subject)?;
        let prepared = Prepared::new(&t)?;
        check(
            prepared.id[0] == subject.0 * 6 && prepared.id[1] == 65,
            "scatter_keys",
        )?;
        let rows = (0..PAIRS)
            .map(|i| [i, i % 2, 10000, 30000, 5000, 20000])
            .collect::<Vec<_>>();
        base.push(json!([receipt::identity(&t, 73), rows]));
        let more = (0..PAIRS)
            .map(|i| [i, i % 4, 2200, 15000])
            .collect::<Vec<_>>();
        extra.push(json!([prepared.id, prepared.ns, more]));
    }
    Ok((
        json!({"scatter":[controls(None)?,extra],"scale":[null,null,[null,base]]}),
        json!([["scale","route","snapshot",{"selected":73}]]),
    ))
}

#[test]
fn prepared_route_requires_two_stable_comparisons_and_a_matching_parent() -> Result<()> {
    let (raw, mut parent) = fixture()?;
    let route = |raw: &Value, parent: &Value| -> Result<Value> {
        Ok(replay(raw, parent)?.last().ok_or("scatter_missing")?[2].clone())
    };
    let ok = route(&raw, &parent)?;
    assert_eq!(ok["selected"], 103);
    assert_eq!(ok["authority"], json!([]));
    assert_eq!(ok["dispatch"], false);
    assert_eq!(ok["promote"], false);
    let mut outlier = raw.clone();
    outlier["scatter"][1][1][2][30][2] = json!(2267);
    assert_eq!(route(&outlier, &parent)?["decision"], "wtn_bounds");
    let mut tie = raw.clone();
    for row in tie["scatter"][1][0][2].as_array_mut().unwrap() {
        row[2] = json!(4850);
        row[3] = json!(20000);
    }
    assert_eq!(route(&tie, &parent)?["decision"], "text_bounds");
    for selected in [Value::Null, json!(75)] {
        parent[0][3]["selected"] = selected;
        assert_eq!(route(&raw, &parent)?["decision"], "base_hold");
    }
    Ok(())
}

#[test]
fn mixed_cursors_revisions_and_order_are_bound_to_one_screen() -> Result<()> {
    let (raw, parent) = fixture()?;
    for (pointer, bad) in [
        ("/scatter/0/0", json!("")),
        ("/scatter/0/2/0", json!(18)),
        ("/scatter/1/0/0", raw["scatter"][1][1][0].clone()),
        ("/scatter/1/0/1", json!(0)),
        ("/scatter/1/0/2/0/1", json!(2)),
        ("/scatter/1/0/2/1/0", json!(0)),
        ("/scatter/1/0/2/30/3", json!(0)),
        ("/scatter/1/1/2", json!([])),
        ("/scale/2/1", Value::Null),
    ] {
        let mut x = raw.clone();
        *x.pointer_mut(pointer).unwrap() = bad;
        assert!(replay(&x, &parent).is_err(), "{pointer}");
    }
    let skip = json!({"scale":[null,null,[null,null]],"scatter":[controls(None)?,[]]});
    let pages = replay(&skip, &json!([]))?;
    assert_eq!(pages.last().unwrap()[2]["decision"], "screen");
    assert!(!pages.iter().any(|r| r[1] == "pair"));
    Ok(())
}

#[test]
fn text_and_wtn_keep_their_original_alternation() {
    for (i, mut order) in ORDER.into_iter().enumerate() {
        let at = |arm| order.iter().position(|x| *x == arm).unwrap();
        assert_eq!(at(1) < at(0), i % 2 == 1);
        assert_eq!(at(2) < at(0), i % 2 == 1);
        order.sort();
        assert_eq!(order, [0, 1, 2]);
    }
}
