include!("../order/page.rs");

pub fn hold(rows: &mut Vec<Vec<Value>>, reply: &Value) -> io::Result<()> {
    let entries = match reply {
        Value::String(text) => text.lines().map(Value::from).collect::<Vec<_>>(),
        Value::Object(fields) if fields.contains_key("found") => {
            let mut body = vec![json!({"error":reply["error"]})];
            body.extend(
                reply["found"]
                    .as_array()
                    .ok_or(io::ErrorKind::InvalidData)?
                    .iter()
                    .cloned(),
            );
            body
        }
        _ => vec![reply.clone()],
    };
    if entries.len() > 4096 || entries.iter().any(|v| charge(v) > 3760) {
        return Err(io::ErrorKind::InvalidData.into());
    }
    rows.push(entries);
    Ok(())
}

pub fn choose(
    input: &mut impl BufRead,
    out: &mut impl Write,
    records: Vec<Vec<Value>>,
) -> io::Result<()> {
    let mut state = Session {
        records,
        left: 4096,
        reserve: 0,
    };
    let mut raw = Vec::new();
    loop {
        raw.clear();
        if input
            .by_ref()
            .take(MAX as u64 + 1)
            .read_until(b'\n', &mut raw)?
            == 0
        {
            return Ok(());
        }
        if raw.len() > MAX {
            return Err(io::ErrorKind::InvalidData.into());
        }
        let answer = match serde_json::from_slice::<(u8, Value)>(&raw) {
            Ok((52, q)) => state.answer(q),
            _ => None,
        };
        writeln!(out, "{}", json!([52, answer]))?;
        out.flush()?
    }
}
