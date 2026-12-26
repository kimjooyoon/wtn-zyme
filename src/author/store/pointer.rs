fn pointer(v: &Value, p: &str) -> R<Vec<Value>> {
    if p.is_empty() {
        return Ok(vec![]);
    }
    let mut path = vec![];
    let mut current = Some(v);
    for k in p.strip_prefix('/').ok_or((27, 1))?.split('/') {
        let key = k.replace("~1", "/").replace("~0", "~");
        if key.replace('~', "~0").replace('/', "~1") != k {
            return Err((27, 1));
        }
        if let Some(Value::Array(a)) = current {
            let i = if key == "-" {
                a.len()
            } else {
                key.parse::<usize>().map_err(|_| (27, 1))?
            };
            if key != "-" && key != i.to_string() {
                return Err((27, 1));
            }
            path.push(json!(i));
            current = a.get(i);
        } else {
            current = current.and_then(|v| v.get(&key));
            path.push(json!(key));
        }
    }
    Ok(path)
}

fn value(kind: &str, args: &[String]) -> R<Value> {
    match (kind, args) {
        ("null", []) => Ok(Value::Null),
        ("array", []) => Ok(json!([])),
        ("object", []) => Ok(json!({})),
        ("str", [s]) => Ok(json!(s)),
        ("u64", [s]) => s.parse::<u64>().map(Value::from).map_err(|_| (27, 0)),
        ("i64", [s]) => s.parse::<i64>().map(Value::from).map_err(|_| (27, 0)),
        ("bool", [s]) => s.parse::<bool>().map(Value::from).map_err(|_| (27, 0)),
        _ => Err((27, 2)),
    }
}
