use super::*;

#[test]
fn retained_page_is_discoverable_and_its_example_is_budget_exact() {
    let mut agent = fresh();
    let detail = all(&mut agent, json!(["show", "retained_page"]));
    let mut input = detail[2]["example"].clone();
    assert_eq!(detail[1]["dispatch"], false);
    assert_eq!(detail[1]["authority"], json!([]));
    assert_eq!(
        agent.request(&input).unwrap(),
        json!([64,108,{"count":1,"items":[{"hex":"ff"}],"bytes":14,"next_index":null},false])
    );
    input[4] = 13.into();
    assert_eq!(
        agent.request(&input).unwrap()[2],
        json!({"hold":"oversize_head","required":14})
    );
}

fn page() -> Value {
    let actor = [1, 1, 2, 1];
    let next = [1, 1, 2, 2];
    let orders = [
        [1, 1, 1, 3, 1, 0],
        [2, 0, 2, 3, 1, 0],
        [1, 1, 1, 3, 1, 0],
        [3, 0, 2, 4, 2, 1],
    ];
    let grants = [[1, 4, 1, 1, 2, 1]];
    json!([
        64,
        108,
        [actor, orders, grants, next, grants, next],
        [[1, "ff"], [2, "ff"], [3, "6666"]],
        262144
    ])
}

#[test]
fn retained_grants_are_checked_before_creating_page_local_aliases() {
    let mut a = fresh();
    for named in [false, true] {
        for live in [false, true] {
            for supplied in [false, true] {
                let mut wire = page();
                if !named {
                    wire[2][2] = json!([])
                }
                if !live {
                    wire[2][4] = json!([])
                }
                if !supplied {
                    wire[3].as_array_mut().unwrap().remove(0);
                }
                let expected = if named && live && supplied {
                    json!([{"hex":"ff"},0,0,"ff"])
                } else {
                    json!([null,{"hex":"ff"},null,"ff"])
                };
                let answer = a.request(&wire).unwrap();
                assert_eq!(answer[2]["items"], expected);
                assert_eq!(answer[3], false);
                for cap in 1..=expected.to_string().len() + 1 {
                    wire[4] = cap.into();
                    let r = a.request(&wire).unwrap();
                    let prefix = (1..=4).rev().find(|&n| {
                        json!(&expected.as_array().unwrap()[..n]).to_string().len() <= cap
                    });
                    match prefix {
                        Some(n) => {
                            let items = json!(&expected.as_array().unwrap()[..n]);
                            assert_eq!(
                                r[2],
                                json!({"items":items,"count":n,"bytes":items.to_string().len(),"next_index":(n<4).then_some(n)})
                            );
                        }
                        None => assert_eq!(
                            r[2],
                            json!({"hold":"oversize_head","required":json!([expected[0]]).to_string().len()})
                        ),
                    }
                }
            }
        }
    }
}

#[test]
fn stale_scope_and_inconsistent_inputs_cannot_publish_a_partial_page() {
    let mut a = fresh();
    for (at, n) in [(0, 3), (1, 3), (2, 3), (2, 0), (3, 1), (3, 3)] {
        let mut q = page();
        q[2][5][at] = json!(n);
        assert_eq!(
            a.request(&q).unwrap(),
            json!([64,108,{"hold":"stale"},false])
        );
    }
    for rows in [
        json!([[1, "00"], [2, "ff"]]),
        json!([[1, "ff"], [1, "ff"]]),
        json!([[3, "FF"]]),
        json!([[9, "00"]]),
    ] {
        let mut q = page();
        q[3] = rows;
        q[4] = json!(1);
        assert!(a.request(&q).is_err());
    }
    let mut q = page();
    q[2][4] = json!([]);
    q[3][0][1] = json!("616263");
    let result = a.request(&q).unwrap();
    assert_eq!(result[2]["items"], json!([null,{"hex":"ff"},null,"ff"]));
    assert!(!result.to_string().contains("abc"));
}
