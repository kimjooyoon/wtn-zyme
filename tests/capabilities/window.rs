use super::*;

fn compare(pages: &[Value]) -> (Value, Value) {
    let (wire, out) = Agent::compile_preview_group(pages).unwrap();
    assert_eq!(Agent::stream_preview_group(&wire, true).unwrap(), out);
    assert_eq!(Agent::stream_preview_group(&wire, false).unwrap(), out);
    let frame: Value = serde_json::from_slice(&wire).unwrap();
    let reply: Value = serde_json::from_slice(&out).unwrap();
    assert_eq!(fresh().request(&frame).unwrap(), reply);
    (frame, reply)
}

fn result(page: &Value, row: usize) -> &Value {
    &page[2][row][0]["preview"]
}

#[test]
fn cache_uses_the_entire_prefix_and_never_reuses_an_authorization() {
    let intent = "1".repeat(64);
    let read = "a".repeat(64);
    let effect = "b".repeat(64);
    let actions = json!([intent, [[read, "read", 5], [effect, "effect", 0]]]);
    let pages = ["resume_stop", "resume_branch"].map(|op| {
        let row =
            |attempts: Value, grants: Value| json!([op, [actions, [intent, attempts], grants]]);
        json!([
            row(json!([]), json!([])),
            row(json!([]), json!([5])),
            row(json!([[read, "failed"]]), json!([5])),
            row(json!([[effect, "uncertain"]]), json!([5])),
            row(json!([[effect, "uncertain"]]), json!([])),
            row(json!([]), json!([6]))
        ])
    });
    let (_, reply) = compare(&pages);
    for (i, page) in reply[2].as_array().unwrap().iter().enumerate() {
        assert_eq!(
            result(page, 0),
            &if i == 0 {
                json!(["need_read", 5])
            } else {
                json!(["stop", null])
            }
        );
        assert_eq!(result(page, 1)[1], read);
        assert_eq!(
            result(page, 2)[0],
            if i == 0 { "exhausted" } else { "stop" }
        );
        assert_eq!(result(page, 3), &json!(["hold", effect]));
        assert_eq!(result(page, 4), result(page, 3));
        assert_eq!(result(page, 0), result(page, 5));
    }
    let mut bad = pages.clone();
    bad[1][4][1][2] = json!([5, 5]);
    assert!(Agent::compile_preview_group(&bad).is_err());
}

#[test]
fn prepared_log_lookup_definitions_and_replacements_match_the_row_oracle() {
    let log = |flush| {
        json!([
            25,
            flush,
            [[7, 17, 2, "0001"], [7, 18, 3, "ff8866"], [7, 0, 2, "0002"]]
        ])
    };
    let generations = [25, 17, 25]
        .into_iter()
        .flat_map(|cut| [17, 18, 19].map(|q| json!(["crash_reply", [log(cut), [7, q]]])))
        .collect::<Vec<_>>();
    let defs = [3, 8, 3]
        .into_iter()
        .flat_map(|pin| [0, 1].map(|q| json!(["fx_origin", [[[1, 2, pin, 0, 2, null]], [[1, q]]]])))
        .collect::<Vec<_>>();
    let prefixes = ["ab", "b", "ab"]
        .into_iter()
        .flat_map(|name| {
            ["", "a", "ab"].map(|q| json!(["fx_prefix", [[["a", 9], [name, 8]], [q]]]))
        })
        .collect::<Vec<_>>();
    let links = [1, 2, 1]
        .into_iter()
        .flat_map(|target| {
            [1, 3, 4, 5].map(|q| json!(["fd_retired", [[1, 2], [[3, 4], [4, target]], q]]))
        })
        .collect::<Vec<_>>();
    let pages = [
        json!(generations),
        json!(defs),
        json!(prefixes),
        json!(links),
        json!(generations),
    ];
    let (_, v) = compare(&pages);
    assert_eq!(v[2][0], v[2][4]);
    for (i, n) in [3, 2, 3, 4].into_iter().enumerate() {
        let p = &v[2][i];
        assert!((0..n).any(|j| result(p, j) != result(p, n + j)));
        for j in 0..n {
            assert_eq!(result(p, j), result(p, 2 * n + j));
        }
    }
    let mut stale = pages.clone();
    stale[3][2][1][1] = json!([[3, 4], [4, 3]]);
    assert!(Agent::compile_preview_group(&stale).is_err());
}

#[test]
fn byte_reader_is_a_subset_of_retained_frames_and_preserves_fallback() {
    let n = json!([["fx_prefix", [[["abc", 1], ["c", 2]], ["a"]]]]);
    let (frame, _) = compare(&[n.clone(), n]);
    let text = frame.to_string();
    let escaped = text.replace("abc", r"\u0061bc");
    assert_ne!(text, escaped);
    assert!(Agent::stream_preview_group(escaped.as_bytes(), true).is_none());
    assert_eq!(
        Agent::stream_columns(escaped.as_bytes()),
        Agent::stream_columns(text.as_bytes())
    );
    let original = text.as_bytes();
    for i in 0..original.len() {
        for c in [
            0, 12, b'0', b'1', b'9', b'-', b'"', b'\\', b',', b':', b'[', b']', b' ', 255,
        ] {
            let mut changed = original.to_vec();
            changed[i] = c;
            let raw = Agent::stream_preview_group(&changed, false);
            let fresh = Agent::stream_preview_group(&changed, true);
            if fresh.is_some() {
                assert_eq!(raw, fresh, "{i} {c}");
            }
            assert_eq!(Agent::stream_columns(&changed), raw, "{i} {c}");
        }
        assert!(Agent::stream_columns(&original[..i]).is_none());
    }
    let mut a = fresh();
    let route = all(&mut a, json!(["show", "preview_group"]));
    let w = all(&mut a, json!(["show", route[1]["window"]]));
    assert_eq!(w[1]["prefix"].as_array().unwrap().len(), 6);
    assert_eq!(w[2]["query"], json!(["work", ["preview_window", "family"]]));
}
