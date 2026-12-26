fn semantic(name: &str, raw: &[u8]) -> R<(Value, bool)> {
    let sealed = match name {
        "ecosystem/equivalence/delivery.json" => {
            "294bfa055fd882d0835ff8ece53feba6ecaa9d7d4f8cbb01d5c587928557dd58"
        }
        "ecosystem/equivalence/then_pack.json" => {
            "976260f9d7b4102bd75cb7a67038052568ffc13c21b427b1631f6afc427257f3"
        }
        _ => "",
    };
    if !sealed.is_empty() && pin(raw) == sealed {
        let bytes = std::str::from_utf8(raw).map_err(|_| (13, 0))?;
        let view = bytes.replacen("\n\"bytes\":\"", "\n\"byte_encoding\":\"", 1);
        let result = layout::parse(view.as_bytes())?.data;
        if !result["byte_encoding"].is_string() || !result["bytes"].is_array() {
            return Err((31, 0));
        }
        return Ok((result, true));
    }
    Ok((layout::parse(raw)?.data, false))
}

fn scan() -> R<Value> {
    let files = paths(&["ls-files", "--cached", "-z"])?;
    let mut aliases = Vec::new();
    let mut nodes = Vec::new();
    for name in files
        .into_iter()
        .filter(|f| f.to_ascii_lowercase().ends_with(".json"))
        .collect::<BTreeSet<_>>()
    {
        validate(&name)?;
        let Some(raw) = read(&name)? else { continue };
        let (view, mapped) = semantic(&name, &raw)?;
        let raw_id = pin(&raw);
        if mapped {
            aliases.push(json!([
                name,
                raw_id,
                ["bytes", 0, "byte_encoding"],
                ["bytes", 1, "bytes"]
            ]));
        }
        nodes.push(json!([name, raw_id, crate::library::hash(&view)]));
    }
    Ok(
        json!({"v":1,"count":nodes.len(),"root":crate::library::hash(&Value::Array(nodes)),"aliases":aliases}),
    )
}
