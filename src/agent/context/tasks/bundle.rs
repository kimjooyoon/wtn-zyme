use super::{Agent, Context, R, Value, array, json, reference};
use crate::{grants, recovery, tranche};
use std::{collections::HashMap, io::Cursor};

mod stream;
pub(crate) use stream::stream;

const BYTES: usize = 1 << 18;

fn encode(value: &Value, scratch: &mut [u8]) -> R<usize> {
    let mut cursor = Cursor::new(scratch);
    serde_json::to_writer(&mut cursor, value).map_err(|_| (4, 0))?;
    Ok(cursor.position() as usize)
}

fn group(rows: &[Value], scratch: &mut [u8], copies: &mut [usize]) -> R<Vec<(usize, usize)>> {
    let mut free = &mut scratch[..BYTES - rows.len() - 1];
    let mut seen = HashMap::<&[u8], usize>::with_capacity(rows.len());
    let mut duplicates = Vec::new();
    for (i, row) in rows.iter().enumerate() {
        let len = encode(row, free).map_err(|(code, _)| (code, i))?;
        let (key, rest) = free.split_at_mut(len);
        free = rest;
        let first = *seen.entry(key).or_insert(i);
        copies[first] += 1;
        if i != first {
            duplicates.push((i, first));
        }
    }
    Ok(duplicates)
}

fn run(row: &Value) -> R<Value> {
    let [key, params] = array(row, 0)? else {
        return Err((27, 0));
    };
    Agent::preview_task(key, params)
}

impl Agent {
    pub fn preview_task(key: &Value, params: &Value) -> R<Value> {
        let name = key.as_str().ok_or((27, 0))?;
        let args = array(params, 1)?;
        if args.len() > 16 {
            return Err((27, 1));
        }
        for arg in args {
            if reference(arg, "2")?.is_some() {
                return Err((36, 0));
            }
        }
        if recovery::STEPS.iter().any(|step| step.name == name) {
            let (data, _, _) = Context::default().execute_task(1, key, params, &[])?;
            return Ok(Value::Array(data));
        }
        let args: Vec<_> = args.iter().collect();
        let value = match grants::STEPS.iter().find(|step| step.name == name) {
            Some(step) => grants::run(step, &args)?,
            None => tranche::execute(key, &args).ok_or((36, 0))??,
        };
        Ok(Value::Array(vec![value]))
    }
}

pub(crate) fn bundle(rows: &Value) -> R<Value> {
    let rows = array(rows, 1)?;
    if !(1..=512).contains(&rows.len()) {
        return Err((4, 1));
    }
    let mut scratch = vec![0; BYTES];
    let mut copies = vec![0; rows.len()];
    let duplicates = group(rows, &mut scratch, &mut copies)?;
    let mut reply = json!([71, rows.len() - duplicates.len(), []]);
    let mut left = BYTES - encode(&reply, &mut scratch)? - (rows.len() - 1);
    let mut output = vec![Value::Null; rows.len()];
    for (i, count) in copies.into_iter().enumerate() {
        if let Some(maximum) = left.checked_div(count) {
            let data = run(&rows[i]).map_err(|(code, _)| (code, i))?;
            let bytes = encode(&data, &mut scratch[..maximum]).map_err(|(code, _)| (code, i))?;
            left -= count * bytes;
            output[i] = data;
        }
    }
    for (dest, src) in duplicates {
        output[dest] = output[src].clone();
    }
    reply[2] = Value::Array(output);
    Ok(reply)
}

#[cfg(test)]
mod tests {
    use super::{BYTES, Value, bundle, json, stream};

    fn fallback(input: &[u8]) -> Option<Vec<u8>> {
        let frame = serde_json::from_slice::<Value>(input).ok()?;
        let [op, rows] = frame.as_array()?.as_slice() else {
            return None;
        };
        if op != 71 {
            return None;
        }
        serde_json::to_vec(&bundle(rows).ok()?).ok()
    }

    #[test]
    fn ordered_shared_and_single_stream_exact_pinned_data() {
        let vectors: Vec<Value> = include_str!("../../../../ci/vectors.jsonl")
            .lines()
            .map(|s| serde_json::from_str(s).unwrap())
            .collect();
        assert_eq!(vectors.len(), 220);
        for (n, unique) in [(220, 220), (440, 220), (1, 1)] {
            let rows = vectors.iter().chain(vectors.iter().rev()).take(n);
            let tasks: Vec<_> = rows.clone().map(|v| (&v[2], &v[3])).collect();
            let data: Vec<_> = rows.map(|v| &v[4]).collect();
            let mut wire = serde_json::to_vec(&(71, tasks)).unwrap();
            let expected = serde_json::to_vec(&(71, unique, data)).unwrap();
            assert_eq!(fallback(&wire).unwrap(), expected);
            assert_eq!(stream(&wire).unwrap(), expected);
            wire.push(b'\n');
            assert_eq!(stream(&wire).unwrap(), expected);
        }
    }

    #[test]
    fn compact_keys_follow_value_field_order_last_key_and_numeric_encoding() {
        let input = br#"[71,[
            ["save_review",[{"a":1,"b":3,"a":2},-0.0]],
            ["save_review",[{"b":3,"\u0061":2},-0.0]],
            ["save_review",[{"a":2,"b":3},0.0]],
            ["save_review",[{"a":2,"b":3},0]],
            ["save_review",[{"a":2,"b":3},0e0]]
        ]] "#;
        let expected = fallback(input).unwrap();
        assert_eq!(expected, b"[71,3,[[null],[null],[null],[null],[null]]]");
        assert_eq!(stream(input).unwrap(), expected);
    }

    #[test]
    fn exact_prefix_validates_all_rows_and_consumes_the_frame() {
        let valid = br#"[71,[["reader_scope",[[1,2,3,4]]]]]"#;
        assert!(stream(valid).is_some());
        for end in 0..valid.len() {
            assert!(stream(&valid[..end]).is_none());
        }
        for noncanonical in [
            br#" [71,[["save_review",[null,null]]]]"#,
            br#"[71, [["save_review",[null,null]]]]"#,
        ] {
            assert!(fallback(noncanonical).is_some());
            assert!(stream(noncanonical).is_none());
        }
        for bad in [
            b"[71,[]]".as_slice(),
            br#"[71,[["reader_scope",[[1,2,3,4]]]],null]"#,
            br#"[71,[["reader_scope",[[1,2,3,4]]]]]{}"#,
            br#"[71,[["save_review",[null,null]],]]"#,
            br#"[71,[["save_review",[null,null]],["plan_reads",[2,[[17]]]]]]"#,
            br#"[71,[["save_review",[null,null]],["save_review",[{"2":[1,0]},null]]]]"#,
            br#"[71,[["save_review",[null,null]],["save_review",[null]]]]"#,
            br#"[71,[["save_review",[1e9999,null]]]]"#,
            br#"[71,[["save_review",["\ud800",null]]]]"#,
            b"[71,[[\"save_review\",[\"\xff\",null]]]]",
        ] {
            assert!(fallback(bad).is_none());
            assert!(stream(bad).is_none());
        }
    }

    #[test]
    fn depth_counts_outer_tuple_and_sequence_like_value() {
        let mut accepted = 0;
        for depth in 120..=128 {
            let mut wire = br#"[71,[["save_review",["#.to_vec();
            wire.extend(std::iter::repeat_n(b'[', depth));
            wire.push(b'0');
            wire.extend(std::iter::repeat_n(b']', depth));
            wire.extend_from_slice(b",null]]]]");
            let expected = fallback(&wire);
            accepted += usize::from(expected.is_some());
            assert_eq!(stream(&wire), expected, "depth {depth}");
        }
        assert!((1..9).contains(&accepted));
    }

    #[test]
    fn row_limit_and_canonical_byte_limit_include_duplicates() {
        let row = json!(["save_review", ["", null]]);
        let blank = serde_json::to_vec(&row).unwrap().len();
        for n in [512, 513] {
            let wire = serde_json::to_vec(&(71, vec![&row; n])).unwrap();
            assert_eq!(stream(&wire).is_some(), n == 512);
            assert_eq!(stream(&wire), fallback(&wire));
        }
        let padded = |n: usize| json!(["save_review", ["x".repeat(n - blank), null]]);
        let long = padded(4095);
        let short = padded(4094);
        let mut rows = vec![&long; 64];
        rows[63] = &short;
        let mut exact = serde_json::to_vec(&(71, &rows)).unwrap();
        assert_eq!(exact.len(), BYTES + 5);
        exact.insert(5, b' ');
        assert_eq!(stream(&exact).unwrap(), fallback(&exact).unwrap());
        rows[63] = &long;
        let over = serde_json::to_vec(&(71, rows)).unwrap();
        assert_eq!(over.len(), BYTES + 6);
        assert!(stream(&over).is_none() && fallback(&over).is_none());
    }

    #[test]
    fn response_limit_includes_header_separators_and_escaped_copies() {
        let empty = json!([{"authority":"none","dispatch":false,"preview":["text",""]}]);
        let row = |width: usize| {
            let room = width - serde_json::to_vec(&empty).unwrap().len();
            let text = "\0".repeat(room / 6) + &"x".repeat(room % 6);
            json!(["body_review", [[text.as_bytes(), text.len(), true], "text"]])
        };
        let block = row(2047);
        let mut rows = vec![&block; 128];
        let exact = row(2039);
        rows[127] = &exact;
        let wire = serde_json::to_vec(&(71, &rows)).unwrap();
        let output = stream(&wire).unwrap();
        assert_eq!(output.len(), BYTES);
        assert_eq!(output, fallback(&wire).unwrap());
        for last in [&row(2040), &block] {
            rows[127] = last;
            let wire = serde_json::to_vec(&(71, &rows)).unwrap();
            assert!(fallback(&wire).is_none() && stream(&wire).is_none());
        }
    }
}
