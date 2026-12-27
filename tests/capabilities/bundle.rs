use super::*;

const LIMIT: usize = 1 << 18;

fn vectors() -> impl Iterator<Item = Value> {
    include_str!("../../ci/vectors.jsonl")
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
}

fn run(a: &mut Agent, row: &Value) -> Value {
    a.request(&json!([52, {
        "call":"task", "args":["run",row[0],row[1]], "tokens":4096, "remaining":8192
    }]))
    .unwrap()
}

fn reject(a: &mut Agent, frame: Value) {
    let error = serde_json::to_value(a.respond(Ok(frame))).unwrap();
    assert_eq!(error[0], -1);
    assert_eq!(error.as_array().unwrap().len(), 3);
}

fn bytes(v: &Value) -> usize {
    serde_json::to_vec(v).unwrap().len()
}

#[test]
fn every_vector_matches_task_run_including_spread_and_reversed_duplicates() {
    let mut a = fresh();
    let mut rows = Vec::new();
    let mut data = Vec::new();
    for mut v in vectors() {
        let row = json!([v[2], v[3]]);
        let page = run(&mut a, &row);
        assert!(page[1]["next"].is_null());
        assert_eq!(page[1]["data"], v[4], "{}", v[2]);
        if v[2] == "receipt_rows" {
            assert!(v[4].as_array().unwrap().len() > 1);
        }
        let mut extra = row.clone();
        extra[1].as_array_mut().unwrap().push(Value::Null);
        reject(&mut a, json!([71, [extra]]));
        rows.push(row);
        data.push(v[4].take());
    }
    assert_eq!(rows.len(), 220);
    rows.extend(rows.clone().into_iter().rev());
    let result = a.request(&json!([71, rows])).unwrap();
    assert_eq!(result[0], 71);
    assert_eq!(result[1], data.len());
    let output = result[2].as_array().unwrap();
    assert_eq!(output.len(), 2 * data.len());
    for (i, expected) in data.iter().chain(data.iter().rev()).enumerate() {
        assert_eq!(&output[i], expected, "row {i}");
    }
}

#[test]
fn tool_deduplicates_and_retains_one_page_only_on_success() {
    let mut a = fresh();
    let v = vectors().next().unwrap();
    let row = json!([v[2], v[3]]);
    let request =
        |rows: Value| json!({"call":"task","args":["batch",rows],"tokens":4096,"remaining":8192});
    let refused = a.tool(&request(json!([row, ["claim", []]])));
    assert!(refused["data"].is_null());
    let r = a.tool(&request(json!([row, row])));
    assert_eq!(r["ref"], 1, "{r}");
    assert_eq!(r["data"], json!([[71, 2, 1], v[4], v[4]]));
    let saved = a.tool(&json!({"get":1,"tokens":4096,"remaining":8192}));
    assert_eq!(r["data"], saved["data"]);
    let recent = a.tool(&json!({"call":"task","args":["recent"],"remaining":8192}));
    assert_eq!(recent["data"], json!([[1, "task", 2, 1, []]]));
    let edges = a.tool(&json!({"call":"task","args":["edges",1],"remaining":8192}));
    assert_eq!(edges["data"][1], json!(["batch", 1, 71, 2, 1]));
}

#[test]
fn exact_name_and_compact_argument_bytes_define_identity() {
    let mut a = fresh();
    let args = vec![Value::Null; 5];
    let join = json!(["receipt_join", args]);
    let status = json!(["receipt_status", args]);
    let prefix = "x".repeat(4096);
    let pos = json!(["save_review", [prefix, 0.0]]);
    let neg = json!(["save_review", [prefix, -0.0]]);
    let rows = json!([join, pos, status, neg, pos, join, neg]);
    let expected = json!([
        71,
        4,
        [
            [null],
            [null],
            run(&mut a, &status)[1]["data"],
            [null],
            [null],
            [null],
            [null]
        ]
    ]);
    assert_eq!(a.request(&json!([71, rows])).unwrap(), expected);
    assert_eq!(
        a.request(&json!([71, [pos, pos]])).unwrap(),
        json!([71, 1, [[null], [null]]])
    );
}

#[test]
fn malformed_tail_and_nonpreview_routes_fail_without_retaining_or_spending() {
    let mut a = fresh();
    let installed = json!(["trial_live", [null, 1]]);
    let before = run(&mut a, &installed);
    assert_eq!(before[1]["ref"], 1);
    let good = json!(["reader_scope", [[1, 2, 3, 4]]]);
    let frame = json!([71, [good]]);
    let expected = json!([71, 1, [[{"preview":3, "authority":"none", "dispatch":false}]]]);
    assert_eq!(a.request(&frame).unwrap(), expected);
    for request in [
        json!([71]),
        json!([71, null]),
        json!([71, []]),
        json!([71, [good], []]),
        json!([71, vec![good.clone(); 513]]),
    ] {
        reject(&mut a, request);
    }
    for bad in [
        Value::Null,
        json!([]),
        json!(["reader_scope"]),
        json!(["reader_scope", null]),
        json!(["reader_scope", []]),
        json!(["reader_scope", [[1, 2, 3, 0]]]),
        json!(["reader_scope", good[1], []]),
        json!(["reader_scope ", good[1]]),
        json!(["READER_SCOPE", good[1]]),
        json!(["grant_snapshot.host_identity_binding", good[1]]),
        installed,
        json!([1, [null, 1]]),
        json!([[1,1,[["digest",{"1":[0]}]],[{"0":[0]}]],[0]]),
        json!(["install", []]),
        json!(["claim", []]),
        json!(["scoped", good[1]]),
        json!(["run", good]),
        json!([3, []]),
        json!([71, [good]]),
        json!(["save_review",[{"2":[1,0]},null]]),
        json!(["save_review",[null,{"2":[]}]]),
        json!(["save_review",[null,{"2":"invalid"}]]),
    ] {
        reject(&mut a, json!([71, [good, good, bad]]));
    }
    let literal = json!(["save_review",[[{"2":[1,0]}],{"2":[],"more":true}]]);
    assert_eq!(
        a.request(&json!([71, [literal]])).unwrap(),
        json!([71, 1, [[null]]])
    );
    assert_eq!(a.request(&frame).unwrap(), expected);
    let page = a.tool(&json!({"get":1,"remaining":8192,"tokens":4096}));
    assert_eq!(page["data"], before[1]["data"]);
    let after = run(&mut a, &good);
    assert_eq!(after[1]["ref"], 2);
    assert_eq!(after[1]["data"], expected[2][0]);
    let recent = a.tool(&json!({"call":"task","args":["recent"],"remaining":8192}));
    assert_eq!(
        recent["data"],
        json!([[2, "task", 1, 0, []], [1, "task", 1, 0, []]])
    );
}

#[test]
fn rows_charge_all_duplicates_and_escaped_utf8_including_punctuation() {
    let mut a = fresh();
    for n in [1, 512] {
        let mut rows = Value::Array(vec![json!(["save_review", ["", "\u{2028}\n\"\\"]]); n]);
        let spare = LIMIT - bytes(&rows);
        let width = spare / n;
        for row in rows.as_array_mut().unwrap() {
            row[1][0] = Value::String("z".repeat(width));
        }
        let last = width + spare % n;
        rows[n - 1][1][0] = Value::String("z".repeat(last));
        assert_eq!(bytes(&rows), LIMIT);
        let result = a.request(&json!([71, rows])).unwrap();
        assert_eq!(result[1], 1 + usize::from(last != width));
        assert_eq!(result[2].as_array().unwrap().len(), n);
        rows[n - 1][1][0] = Value::String("z".repeat(last + 1));
        assert_eq!(bytes(&rows), LIMIT + 1);
        assert!(matches!(a.request(&json!([71, rows])), Err((4, _))));
    }
}

#[test]
fn complete_response_charges_escaped_text_before_copying_duplicates() {
    let mut a = fresh();
    let row = |s: &str| json!(["body_review", [[s.as_bytes(), s.len(), true], "text"]]);
    let data = |s: &str| json!([{"authority":"none","dispatch":false,"preview":["text",s]}]);
    let block = "\0".repeat(4096);
    let mut rows = vec![row(&block); 10];
    let mut output = vec![data(&block); 10];
    output.push(data(""));
    let spare = LIMIT - bytes(&json!([71, 2, output]));
    let mut tail = "\0".repeat(spare / 6) + &"x".repeat(spare % 6);
    assert!(tail.len() < 4096);
    rows.push(row(&tail));
    output[10] = data(&tail);
    let result = a.request(&json!([71, rows])).unwrap();
    assert_eq!(bytes(&result), LIMIT);
    assert_eq!(result, json!([71, 2, output]));
    tail.push('x');
    rows[10] = row(&tail);
    assert!(matches!(a.request(&json!([71, rows])), Err((4, _))));
    rows[10] = row(&block);
    assert!(matches!(a.request(&json!([71, rows])), Err((4, _))));
}

#[test]
fn one_expanding_preview_is_bounded_even_when_its_input_fits() {
    let mut a = fresh();
    let v = vectors().find(|v| v[2] == "proof_gate").unwrap();
    let mut row = json!([v[2], v[3]]);
    row[1][4][3] = json!([v[3][4][3][0]]);
    row[1][3] = json!([v[3][3][0]]);
    let small = a.request(&json!([71, [row]])).unwrap();
    let single = &small[2][0][0]["preview"][0];
    assert_eq!(single[2], "recheck");
    let count = LIMIT / bytes(single) + 1;
    row[1][3] = Value::Array(vec![v[3][3][0].clone(); count]);
    let frame = json!([71, [row]]);
    assert!(count <= 8192 && bytes(&frame[1]) < LIMIT);
    assert_eq!(a.request(&frame), Err((4, 0)));
}
