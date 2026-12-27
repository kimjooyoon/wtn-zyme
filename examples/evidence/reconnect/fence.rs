use super::*;

pub(super) fn check(
    c: &mut Channel,
    input: &Value,
    report: &Value,
    read: &Value,
    [base, a, b]: [Vec<u8>; 3],
) -> Value {
    let add = |extra: Value| {
        let mut v = input.clone();
        v.as_array_mut().unwrap().push(extra);
        v
    };
    let mut errors = vec![];
    for mask in 0..4 {
        let mut fields = json!({"payment":"unknown","retry":true,"next":{"name":"buy"}});
        let mut expected = vec![];
        for (bit, key) in ["earnings_error", "next_error"].iter().enumerate() {
            if mask & (1 << bit) != 0 {
                fields[*key] = json!("hidden");
                expected.push(*key);
            }
        }
        let value = task(c, "receipt_errors", add(fields));
        assert_eq!(
            value,
            json!({"payment":report,"diagnostics":expected,"dispatch":false,"retry":false})
        );
        errors.push(json!([
            value["payment"]["paid"],
            value["diagnostics"].as_array().unwrap().len()
        ]));
    }
    let saved = task(c, "receipt_replay", add(Value::Null));
    let mut reopened = Channel::new(host::zyme().arg("0"));
    let mut records = vec![];
    for (i, answer) in [
        saved.clone(),
        task(c, "receipt_replay", add(saved["record"].clone())),
        task(
            &mut reopened,
            "receipt_replay",
            add(saved["record"].clone()),
        ),
        task(&mut reopened, "receipt_replay", add(json!("0".repeat(64)))),
    ]
    .iter()
    .enumerate()
    {
        if i < 3 {
            assert_eq!(answer, &saved)
        }
        let confirmed = i < 3 && report["reported"] == "paid";
        assert_eq!(
            answer["reported"],
            if confirmed { "paid" } else { "unknown" }
        );
        assert_eq!(answer["record"].is_null(), !confirmed);
        for key in ["authority", "dispatch", "retry"] {
            assert_eq!(answer[key], false);
        }
        records.push(u8::from(answer["reported"] == "paid"));
    }
    reopened.finish();
    let n = base.len();
    assert!(n > 0);
    let mut replay = vec![];
    for cut in ["before_append", "after_append", "after_commit", "unknown"] {
        let mut outcomes = vec![];
        for case in 0..4 {
            let (mut x, mut y) = (a.clone(), b.clone());
            let diff = match case {
                1 => {
                    x.pop();
                    json!([0, n - 1])
                }
                2 => {
                    y.push(255);
                    json!([1, n])
                }
                3 => {
                    x.push(0);
                    y[0] ^= 1;
                    json!([1, 0])
                }
                _ => Value::Null,
            };
            let frames = [hex::encode(&base), hex::encode(x), hex::encode(y)];
            let value = task(
                c,
                "replay_fence",
                json!([input[0], input[1], input[2], ["buy", cut, null], frames]),
            );
            assert_eq!(&value["read"], if case == 0 { read } else { &Value::Null });
            assert_eq!(value["divergence"], diff);
            assert_eq!(value["retry"], false);
            assert_eq!(value["dispatch"], false);
            outcomes.push(json!([
                u8::from(!value["read"].is_null()),
                value["divergence"]
            ]));
        }
        replay.push(outcomes);
    }
    json!([n, errors, records, replay])
}
