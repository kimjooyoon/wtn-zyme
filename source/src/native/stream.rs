use super::{Result, bundle, hash, replies};
use serde_json::{Value, json};

const TASKS: usize = 220;
const VECTORS: &str = include_str!("../../../ci/vectors.jsonl");

struct Packet {
    name: &'static str,
    text: String,
    want: Value,
}

fn packet(name: &'static str, text: String, want: Value) -> Packet {
    Packet { name, text, want }
}

fn batch(rows: &[&str]) -> String {
    format!("[71,[{}]]", rows.join(","))
}

fn saved(raw: &str) -> String {
    format!(r#"["save_review",[null,{raw}]]"#)
}

fn group(values: &[&str]) -> String {
    let rows: Vec<_> = values.iter().map(|v| saved(v)).collect();
    format!("[71,[{}]]", rows.join(","))
}

fn copies(name: &'static str, values: &[&str], n: usize) -> Packet {
    let data = vec![json!([null]); values.len()];
    packet(name, group(values), json!([71, n, data]))
}

fn vectors(cases: &[Value]) -> Result<Packet> {
    if cases.len() != TASKS || VECTORS.lines().count() != TASKS {
        return Err("stream case count".into());
    }
    let mut rows = Vec::with_capacity(TASKS);
    for (line, case) in VECTORS.lines().zip(cases) {
        if serde_json::from_str::<Value>(line)? != *case {
            return Err("stream vector mismatch".into());
        }
        let prefix = format!("[{},{},{},", case[0], case[1], case[2]);
        let rest = line.strip_prefix(&prefix).ok_or("stream vector prefix")?;
        let mut args = serde_json::Deserializer::from_str(rest).into_iter::<Value>();
        args.next().ok_or("stream vector arguments")??;
        rows.push(format!("[{},{}]", case[2], &rest[..args.byte_offset()]));
    }
    let both: Vec<_> = rows
        .iter()
        .chain(rows.iter().rev())
        .map(String::as_str)
        .collect();
    let data: Vec<_> = cases
        .iter()
        .chain(cases.iter().rev())
        .map(|v| &v[4])
        .collect();
    Ok(packet("vectors", batch(&both), json!([71, TASKS, data])))
}

fn wrapped(v: Value) -> Value {
    json!([{"authority":"none","dispatch":false,"preview":v}])
}

fn task(args: Value, body: Value) -> Packet {
    let text = format!(r#"[52,{{"call":"task","args":{args},"tokens":4096}}]"#);
    packet("session", text, json!([52, body]))
}

fn run_scope(id: usize, scope: &Value) -> Packet {
    task(
        json!(["run", scope[0], scope[1]]),
        json!({"ref":id,"n":1,"data":wrapped(json!(3))}),
    )
}

fn read(id: usize, body: Value) -> Packet {
    let text = json!([52,{"get":id,"tokens":4096}]).to_string();
    packet("session", text, json!([52, body]))
}

fn read_first() -> Packet {
    read(1, json!({"ref":1,"n":1,"data":wrapped(json!(3))}))
}

fn identity(s: &str) -> Vec<Packet> {
    let escaped = s.replace("reader_scope", r"reader\u005fscope");
    let text = json!("]], [\"\\/\n\r\t\0€🚀").to_string();
    let unicode = text
        .replace('/', r"\/")
        .replace("€🚀", r"\u20ac\ud83d\ude80");
    let data = wrapped(json!(3));
    let zero = json!(["q_flight", [[[1, 1, 0, 1, 0]]]]).to_string();
    let negative = zero.replacen(",0,", ",-0,", 1);
    let typed = wrapped(json!([[1, 1]]));
    vec![
        packet(
            "space",
            format!("[71,[ \t{escaped}\r, {s} \t]]\r"),
            json!([71, 1, [data, data]]),
        ),
        packet("between", format!("[71, [ {s} ]] "), json!([71, 1, [data]])),
        copies("escaped", &[&text, &unicode, "null", &text], 2),
        copies(
            "order",
            &[r#"{"a":1,"z":{"v":[2,3]}}"#, r#"{"z":{"v":[2,3]},"a":1}"#],
            1,
        ),
        copies(
            "last_key",
            &[
                r#"{"a":1,"z":{"v":[2,3]},"a":2}"#,
                r#"{"a":2,"z":{"v":[2,3]}}"#,
            ],
            1,
        ),
        copies("zero", &["-0", "0", "-0.0", "0.0", "0e0", "-0E+1", "0"], 3),
        copies("exponent", &["1", "1.0", "1e0", "1.00E+00", "1"], 2),
        packet(
            "typed_zero",
            batch(&[&zero, &zero]),
            json!([71, 1, [typed, typed]]),
        ),
        packet(
            "typed_negative",
            batch(&[&zero, &negative]),
            json!([-1, 27, 1]),
        ),
    ]
}

fn invalid_stream(s: &str) -> Vec<Packet> {
    let ok = batch(&[s, s]);
    let open = &ok[..ok.len() - 1];
    let malformed = [
        "[71,[".into(),
        format!("[71,[{s},"),
        open.into(),
        format!("{ok}x"),
        format!("{ok}{ok}"),
        format!("[71,[{s},]]"),
        format!("[71,[,{s}]]"),
        format!("[71,[{s} {s}]]"),
        group(&["01"]),
        group(&["1e9999"]),
        group(&[r#""\x41""#]),
        group(&[r#""\ud800""#]),
        group(&[r#""\udc00""#]),
        group(&["\"a\u{1}b\""]),
        group(&[r#""unterminated"#]),
        format!("[71,[null,{s},}}]"),
        format!("[71,[null,{s}]] trailing"),
    ];
    let mut out: Vec<_> = malformed
        .into_iter()
        .map(|v| packet("parse", v, json!([-1, 13, 0])))
        .collect();
    let reference = saved(r#"{"2":0,"\u0032":[1,0]}"#);
    let missing = json!(["missing", []]).to_string();
    out.extend([
        packet("extra_arg", format!("{open},true]"), json!([-1, 12, 0])),
        packet("reference", batch(&[s, s, &reference]), json!([-1, 36, 2])),
        packet(
            "earliest",
            batch(&[s, "null", &missing]),
            json!([-1, 27, 1]),
        ),
        packet("unknown", batch(&[s, s, s, &missing]), json!([-1, 36, 3])),
        packet("empty", batch(&[]), json!([-1, 4, 1])),
    ]);
    out
}

fn nested(left: &str, right: &str, depth: usize) -> String {
    format!("{}0{}", left.repeat(depth), right.repeat(depth))
}

fn limits(c: &[Value]) -> Result<Vec<Packet>> {
    let over = group(&["null"; 513]);
    let short = saved("null");
    let mut rows = [short.as_str(); 512];
    rows[511] = "null";
    let mut out = vec![
        copies("depth_at", &[&nested("[", "]", 123)], 1),
        packet(
            "depth_over",
            group(&[&nested("[", "]", 124)]),
            json!([-1, 13, 0]),
        ),
        packet(
            "object_depth",
            group(&[&nested(r#"{"k":"#, "}", 124)]),
            json!([-1, 13, 0]),
        ),
        copies("rows_at", &["null"; 512], 1),
        packet("rows_over", over.clone(), json!([-1, 4, 1])),
        packet(
            "syntax_before_count",
            format!("{over}x"),
            json!([-1, 13, 0]),
        ),
        packet(
            "arity_before_count",
            format!("{},false]", &over[..over.len() - 1]),
            json!([-1, 12, 0]),
        ),
        packet(
            "count_before_shape",
            over.replacen("save_review", "missing", 1),
            json!([-1, 4, 1]),
        ),
        packet("final", batch(&rows), json!([-1, 27, 511])),
    ];
    for (name, rank, last, count, input, size) in [
        ("input_at", 222, 223, 64, true, 262144),
        ("input_over", 222, 222, 64, true, 262145),
        ("output_at", 224, 225, 128, false, 262144),
        ("output_over", 224, 226, 128, false, 262145),
    ] {
        let mut ranks = vec![rank; count];
        ranks[count - 1] = last;
        let (request, mut want) = bundle::edge(c, &ranks, input, size)?;
        let mut text = request.to_string();
        if size > 262144 {
            want = json!([-1, 4, count - 1]);
        } else if input {
            text = text.replace("body_compare", r"body\u005fcompare");
        }
        out.push(packet(name, text, want));
    }
    Ok(out)
}

fn suite(c: &[Value]) -> Result<Vec<Packet>> {
    if c.len() != 226 {
        return Err("stream bundle count".into());
    }
    let scope = json!(["reader_scope", [[1, 2, 3, 4]]]);
    let s = scope.to_string();
    let mut out = vec![run_scope(1, &scope), vectors(&c[..TASKS])?];
    out.extend(identity(&s));
    out.push(read_first());
    out.extend(invalid_stream(&s));
    out.push(read(2, json!({"at":0,"fault":"reference"})));
    out.extend(limits(c)?);
    out.push(read_first());
    out.push(run_scope(2, &scope));
    out.push(task(
        json!(["recent"]),
        json!({"ref":3,"n":2,"data":[[2,"task",1,1,[1]],[1,"task",1,0,[]]]}),
    ));
    let data = wrapped(json!(3));
    out.push(packet(
        "recovery",
        batch(&[&s, &s]),
        json!([71, 1, [data, data]]),
    ));
    if out.len() > 64
        || out.iter().any(|p| {
            let prefix = match p.name {
                "session" => "[52,",
                "between" => "[71, [",
                _ => "[71,[",
            };
            p.text.contains('\n') || !p.text.starts_with(prefix)
        })
    {
        return Err("invalid stream fixture".into());
    }
    Ok(out)
}

fn wire<'a>(packets: impl Iterator<Item = &'a Packet>, padded: bool) -> Vec<u8> {
    let mut bytes = Vec::new();
    for p in packets {
        if padded && p.name != "session" {
            bytes.push(b' ');
        }
        bytes.extend_from_slice(p.text.as_bytes());
        if p.name != "recovery" {
            bytes.push(b'\n');
        }
    }
    bytes
}

pub(super) fn verify(c: &[Value], run: impl Fn(&[u8]) -> Result<Vec<u8>>) -> Result<Value> {
    let spec = suite(c)?;
    let alone = run(&wire(spec.iter().filter(|p| p.name == "session"), false))?;
    let padded = run(&wire(spec.iter(), true))?;
    let input = wire(spec.iter(), false);
    let direct = run(&input)?;
    if padded != direct {
        return Err("padded stream mismatch".into());
    }
    let got = replies(&direct)?;
    if got.len() != spec.len() {
        return Err("stream reply count".into());
    }
    let mut raw = direct.split_inclusive(|&b| b == b'\n');
    let mut controls = Vec::new();
    let (mut accepted, mut rejected, mut interleaved) = (0, 0, 0);
    for (i, (p, mut reply)) in spec.iter().zip(got).enumerate() {
        let line = raw.next().ok_or("missing stream reply")?;
        if p.name == "session" {
            controls.extend_from_slice(line);
            interleaved += 1;
            reply
                .get_mut(1)
                .and_then(Value::as_object_mut)
                .ok_or("session reply")?
                .remove("left");
        }
        if reply != p.want {
            return Err(format!("unexpected stream reply {} {}", i + 1, p.name).into());
        }
        match reply[0].as_i64() {
            Some(71) => accepted += 1,
            Some(-1) => rejected += 1,
            Some(52) if p.name == "session" => (),
            _ => return Err("unknown stream reply".into()),
        }
    }
    if raw.next().is_some() || interleaved != 6 || controls != alone {
        return Err("session state changed".into());
    }
    let prefix = spec.iter().filter(|p| p.text.starts_with("[71,[")).count();
    if prefix + 7 != spec.len() || accepted + rejected != prefix + 1 || rejected == 0 {
        return Err("stream coverage".into());
    }
    Ok(json!({
        "v":1,"tasks":TASKS,"frames":spec.len(),"prefix":prefix,
        "accepted":accepted,"rejected":rejected,"interleaved":interleaved,
        "dispatch":false,"retry":false,"promote":false,
        "sha256":{"input":hash(&input),"output":hash(&direct)}
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn original_order_and_reverse() -> Result<()> {
        let mut cases: Vec<Value> = VECTORS
            .lines()
            .map(serde_json::from_str)
            .collect::<serde_json::Result<_>>()?;
        let p = vectors(&cases)?;
        assert!(p.text.contains(r#""payer":"mina","offers":["#));
        let request: Value = serde_json::from_str(&p.text)?;
        let rows = request[1].as_array().unwrap();
        assert_eq!(rows.len(), 2 * TASKS);
        for (i, v) in cases.iter().enumerate() {
            assert_eq!(rows[i], json!([v[2], v[3]]));
            assert_eq!(rows[i], rows[rows.len() - 1 - i]);
        }
        cases[0][3] = Value::Null;
        assert!(vectors(&cases).is_err());
        Ok(())
    }

    #[test]
    fn padding_keeps_session_and_unterminated_recovery() {
        let scope = json!(["reader_scope", [[1, 2, 3, 4]]]);
        let session = run_scope(1, &scope);
        let s = scope.to_string();
        let data = wrapped(json!(3));
        let recovery = packet("recovery", batch(&[&s, &s]), json!([71, 1, [data, data]]));
        let packets = [session, recovery];
        let task =
            r#"[52,{"call":"task","args":["run","reader_scope",[[1,2,3,4]]],"tokens":4096}]"#;
        for (pad, space) in [(false, ""), (true, " ")] {
            let expected = format!("{task}\n{space}[71,[{s},{s}]]");
            assert_eq!(wire(packets.iter(), pad), expected.as_bytes());
        }
    }
}
