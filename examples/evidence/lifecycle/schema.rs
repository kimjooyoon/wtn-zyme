struct Schema {
    table: Value,
    meta: Value,
}
type Form = (usize, Vec<usize>);
impl Schema {
    fn new(c: &mut Channel) -> Self {
        let meta = load("protocol");
        let entries: Vec<_> = arr(&meta["ops"])
            .iter()
            .enumerate()
            .map(|(i, v)| {
                let forms: Vec<_> = arr(&v[2])
                    .iter()
                    .map(|f| word(f).bytes().map(|b| b - b'0').collect::<Vec<_>>())
                    .collect();
                json!([i, word(&v[0]).as_bytes(), v[1], forms])
            })
            .collect();
        let table = Value::Array(entries);
        assert_eq!(c.call(&json!([44])), json!([44, table]));
        Self { table, meta }
    }
    fn form(&self, r: &Value) -> Form {
        let op = n(&r[0]);
        let args = &arr(r)[1..];
        let mut valid = arr(&self.table[op][3]).iter().filter(|v| {
            let types = arr(v);
            args.len() == types.len()
                && args.iter().zip(types).all(|(arg, ty)| match arg {
                    Value::Number(_) => *ty == 0,
                    Value::String(_) => *ty == 1 || *ty == 2,
                    _ => arg[0] == *ty,
                })
        });
        let sig = arr(valid.next().unwrap()).iter().map(n).collect();
        assert!(valid.next().is_none());
        (op, sig)
    }
    fn lower(&self, c: &mut Channel, events: &[Value]) -> (Value, Value, Vec<u8>) {
        let mut nodes = vec![];
        let mut params = vec![];
        let mut types = vec![];
        let mut roots = vec![];
        let mut expected = String::new();
        let mut offsets = vec![];
        for event in events {
            let (op, signature) = self.form(event);
            let start = expected.len();
            expected.push_str(word(&self.meta["ops"][op][0]));
            let mut refs = vec![];
            for (arg, ty) in arr(event)[1..].iter().zip(signature) {
                let mut param = |kind, value| {
                    let i = nodes.len();
                    nodes.push(json!([1, kind]));
                    params.push(value);
                    types.push(kind);
                    i
                };
                expected.push(' ');
                let idx = match ty {
                    0 if arg.is_number() => {
                        write!(expected, "{}", num(arg)).unwrap();
                        param(0, arg.clone())
                    }
                    0 => {
                        let (a, b) = (param(0, arg[1].clone()), param(0, arg[2].clone()));
                        nodes.push(json!([4, self.meta["kernel"], [a, b]]));
                        write!(expected, "{}", num(&arg[1]) + num(&arg[2])).unwrap();
                        nodes.len() - 1
                    }
                    1 | 2 => {
                        expected.push_str(word(arg));
                        param(ty, json!(word(arg).as_bytes()))
                    }
                    3..=5 => {
                        let bytes = hex::decode(word(&arg[1])).unwrap();
                        let i = param(3, json!(bytes));
                        if ty == 3 {
                            expected.push_str(&hex::encode(bytes));
                            i
                        } else {
                            expected.push_str(if ty == 4 { "sha256-" } else { "check-" });
                            expected.push_str(&sha(&bytes));
                            nodes.push(json!([ty - 2, i]));
                            nodes.len() - 1
                        }
                    }
                    _ => unreachable!(),
                };
                refs.push(idx);
            }
            expected.push('\n');
            offsets.push([nodes.len(), start, expected.len() - start]);
            roots.push(nodes.len());
            nodes.push(json!([5, op, refs]));
        }
        let program = json!([1, nodes]);
        let key = pin(&json!([1, self.table, program]));
        let compiled = c.call(&json!([45, program]));
        assert_eq!(compiled[1], key);
        assert_eq!(compiled[2][0], json!(types));
        assert_eq!(compiled[2][2], json!(roots));
        let graph = arr(&compiled[2][1]);
        assert_eq!(graph.len(), nodes.len());
        let mut previous = None;
        for (i, (node, edge)) in nodes.iter().zip(graph).enumerate() {
            match num(&node[0]) {
                1 => assert_eq!(edge, &json!([node[1], [], null])),
                2 | 3 => assert_eq!(edge, &json!([num(&node[0]) + 2, [node[1]], null])),
                4 => assert!(
                    edge[0] == 0 && edge[1] == node[2] && edge[2][0] == 1 && edge[2][1] == 0
                ),
                5 => {
                    let signer = &self.table[n(&node[1])][2];
                    assert_eq!(edge, &json!([6, node[2], [node[1], signer, previous]]));
                    previous = Some(i);
                }
                _ => unreachable!(),
            }
        }
        let emitted = c.call(&json!([46, key, program, params]));
        assert_eq!(emitted, json!([46, expected.as_bytes(), offsets]));
        let v2 = json!([2, nodes]);
        let strict = c.call(&json!([45, v2]));
        assert_eq!(strict[1], pin(&json!([1, self.table, v2])));
        assert_eq!(strict[2], compiled[2]);
        let current = c.call(&json!([46, strict[1], v2, params]));
        if expected.is_ascii() {
            assert_eq!(current, emitted);
        } else {
            assert!(current[0] == -1 && current[1] == 27);
        }
        (
            json!([key, program, params]),
            emitted,
            expected.into_bytes(),
        )
    }
    fn queries(&self, actors: &Value, ids: &Value, extra: &Value) -> (Value, Vec<u8>) {
        let mut ordered = arr(ids).to_vec();
        ordered.push(json!("missing"));
        let mut items = vec![json!([0]), json!([3]), json!([9])];
        for op in [10, 11] {
            let mut q = vec![json!(op)];
            q.extend_from_slice(&ordered);
            q.extend(arr(ids).iter().rev().cloned());
            items.push(Value::Array(q));
        }
        for (op, people) in [(1, arr(actors)), (4, arr(actors)), (2, ordered.as_slice())] {
            items.extend(people.iter().map(|s| json!([op, s])));
        }
        items.extend_from_slice(arr(extra));
        let mut wire = vec![];
        let mut body = String::new();
        for query in items {
            let op = n(&query[0]);
            body.push_str(word(&self.meta["queries"][op]));
            let mut fields = vec![];
            for f in &arr(&query)[1..] {
                body.push(' ');
                body.push_str(word(f));
                fields.push(word(f).as_bytes());
            }
            body.push('\n');
            wire.push(json!([op, fields]));
        }
        (Value::Array(wire), body.into_bytes())
    }
}
