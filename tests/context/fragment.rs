use super::*;

fn pairs(n: u32) -> Value {
    json!(
        (0..n)
            .map(|i| [
                (537 * i + 65280) % 65536,
                4 * ((i * i + 347 * i + 703) % 10819 + 2)
            ])
            .collect::<Vec<_>>()
    )
}

fn task(a: &mut Agent, args: Value) -> Value {
    a.tool(&json!({"call":"task","args":args,"remaining":65536,"tokens":384}))
}

fn read(a: &mut Agent, mut next: Value, cap: u64) -> Value {
    next["tokens"] = json!(cap);
    next["remaining"] = json!(1 << 24);
    next["reserve"] = json!(512);
    let page = a.tool(&next);
    assert!(!page.is_null() && page.get("fault").is_none(), "{page}");
    assert!(size(&page) <= cap);
    assert!(page["left"].as_u64().unwrap() + size(&page) <= 1 << 24);
    page
}

#[test]
fn claims_leave_the_full_amount_guarded_until_the_last_ordered_byte() {
    let mut a = agent();
    let rev = "1e".repeat(32);
    let rows = pairs(311);
    let expected = a.request(&json!([64, 82, rev, 65535, rows])).unwrap();
    let response = task(&mut a, json!(["run", "claim_plan", [rev, 65535, rows]]));
    let mut next = response["next"].clone();
    assert_eq!(next, json!({"get":1,"from":0,"at":0}), "{response}");
    let reject = |v: Value| assert!(v.get("fault").is_some(), "{v}");
    let feedback = json!(["feedback", 1, "partial", 527]);
    let first = read(&mut a, next.clone(), 112);
    let cursor = first["next"].clone();
    assert_eq!(cursor["at"], first["part"].as_str().unwrap().len());
    reject(task(&mut a, feedback.clone()));
    assert_eq!(task(&mut a, json!(["next", 1]))["data"][0], cursor);
    for request in [
        json!({"get":1,"from":0,"at":1}),
        json!({"get":1,"from":1,"at":cursor["at"]}),
        json!({"get":1,"at":0}),
        json!({"get":1,"from":0,"at":-1}),
        json!({"get":1,"from":0,"at":0,"take":0}),
        json!({"get":1,"from":0,"at":262145}),
        json!({"call":"find","at":0}),
    ] {
        reject(a.tool(&request));
    }
    let mut body = String::new();
    for limit in [112, 256, 126, 4096, 384].into_iter().cycle().take(100) {
        assert_eq!(next["at"], body.len());
        let page = read(&mut a, next, limit);
        body.push_str(page["part"].as_str().unwrap());
        next = page["next"].clone();
        if next.is_null() {
            break;
        }
    }
    assert!(next.is_null());
    assert_eq!(body, expected.to_string());
    reject(a.tool(&cursor));
    assert_eq!(
        task(&mut a, feedback)["data"],
        json!([[1, "claim_plan", "partial", 527]])
    );
}

#[test]
fn oversized_preparation_yields_one_frame_then_the_other_two_checks() {
    let mut a = agent();
    let draft = a
        .request(&json!([64, 82, "cc".repeat(32), 1, pairs(1901)]))
        .unwrap();
    let expected = a
        .request(&json!([64, 80, draft[2][2], draft[3], draft[4]]))
        .unwrap();
    let start = task(
        &mut a,
        json!(["run", "claim_prepare", [draft, draft[2][3], draft[5]]]),
    );
    let mut next = start["next"].clone();
    assert_eq!(next, json!({"get":1,"from":0,"at":0}));
    let mut data = String::new();
    let mut n = 0;
    while next.get("at").is_some() {
        assert_eq!(next["at"], data.len());
        let page = read(&mut a, next, 4096);
        data.push_str(page["part"].as_str().unwrap());
        next = page["next"].clone();
        n += 1;
        assert!(n < 16);
    }
    assert_eq!(next, json!({"get":1,"from":1}));
    assert_eq!(data, expected.to_string());
    let feedback = json!(["feedback", 1, "useful", 527]);
    assert!(task(&mut a, feedback.clone()).get("fault").is_some());
    assert_eq!(read(&mut a, next, 384)["data"], json!([true, true]));
    assert_eq!(
        task(&mut a, feedback)["data"],
        json!([[1, "claim_prepare", "useful", 527]])
    );
}

#[test]
fn fragment_state_is_per_handle_and_disappears_on_eviction() {
    let mut a = agent();
    let start = |a: &mut Agent| {
        task(
            a,
            json!(["run", "claim_plan", ["00".repeat(32), 2, pairs(256)]]),
        )["next"]
            .clone()
    };
    let one = start(&mut a);
    let two = start(&mut a);
    let x = read(&mut a, one, 128);
    let y = read(&mut a, two, 128);
    assert_eq!(x["part"], y["part"]);
    let nx = read(&mut a, x["next"].clone(), 128);
    let ny = read(&mut a, y["next"].clone(), 128);
    assert_eq!(nx["part"], ny["part"]);
    for _ in 0..8 {
        assert!(task(&mut a, json!(["run", "diff", [{}, {}]]))["ref"].is_number());
    }
    assert!(a.tool(&nx["next"]).get("fault").is_some());
    assert!(a.tool(&ny["next"]).get("fault").is_some());
}
