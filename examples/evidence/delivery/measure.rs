fn measurements(row: &Value) -> Value {
    Value::Array(
        row["observed"]
            .as_array()
            .unwrap()
            .iter()
            .map(|m| json!([m["ns"][0], m["ns"][1], m["rss_B"][2], m["wire_B"]]))
            .collect(),
    )
}

fn execute(
    c: &mut Channel,
    host: &mut Channel,
    entry: &Value,
    batch: bool,
) -> (usize, usize, String) {
    let wanted = entry[3].as_array().unwrap();
    let mut step = c.call(entry);
    let mut count = 0;
    let mut clipped = 0;
    let mut at = 0;
    let key = step[1].clone();
    let budget = entry[1][4].as_u64().unwrap() as usize;
    loop {
        assert_eq!(step[0], 69, "{at} {step}");
        assert_eq!(step[1], key);
        assert_eq!(step[2], at);
        let call = &step[3];
        if call.is_null() {
            assert_eq!(at, wanted.len());
            return (count, clipped, key.as_str().unwrap().into());
        }
        assert!(at < wanted.len());
        assert_eq!(call["id"], at + 1);
        assert_eq!(call["method"], "tools/call");
        let params = &call["params"];
        let args = &params["arguments"];
        if batch {
            assert_eq!(params["name"], "reads");
            let ids = args["ids"].as_array().unwrap();
            assert!(!ids.is_empty() && at + ids.len() <= wanted.len());
            assert!(
                ids.iter()
                    .zip(&wanted[at..])
                    .all(|(id, expected)| *id == expected[0])
            );
            assert_eq!(args["same_text"] == true, entry[2][0][5] == true);
            assert_eq!(
                args["max_bytes"].as_u64().unwrap_or_default(),
                budget as u64
            );
        } else {
            assert_eq!(params["name"], "read");
            assert_eq!(args["id"], wanted[at][0]);
        }
        let reply = host.call(call);
        let page = &reply["result"]["structuredContent"];
        let used = if batch {
            if !page["next_index"].is_null() {
                clipped += 1;
            }
            page["items"].as_array().unwrap().len()
        } else {
            1
        };
        assert!(used > 0);
        at += used;
        count += 1;
        step = c.call(&json!([69, key, reply]));
    }
}

fn apply(
    c: &mut Channel,
    exe: [&Path; 2],
    case: Case<'_>,
    profile: &Value,
    decision: &Value,
) -> Value {
    let Case {
        modern,
        role,
        n,
        width,
        repeat,
    } = case;
    let Input {
        _stage,
        root,
        deals,
        ids,
        texts,
    } = case.input('r');
    let init = start(modern);
    let [mut base, mut new] =
        exe.map(|f| Client::open(&mut cmd(f, &root, role), &init, &[], false).c);
    let manifest = ids
        .iter()
        .zip(&texts)
        .map(|(id, t)| json!([id, sha(t.as_bytes()), t.len()]))
        .collect::<Vec<_>>();
    let batch = decision[2] == 3;
    let entry = |cap: usize| {
        json!([
            69,
            [profile[0][0], role, modern, decision[1], cap],
            profile,
            manifest
        ])
    };
    let unpaged = entry(0);
    let calls = if batch { 1 } else { n };
    let mut timings = [vec![], vec![]];
    let mut token = None;
    for r in 0..14 {
        for k in [r % 2, (r + 1) % 2] {
            let now = Instant::now();
            if k == 0 {
                for (i, row) in manifest.iter().enumerate() {
                    let query = send(modern, i + 1, "read", json!({"id":row[0]}));
                    base.input.write_all(&query).unwrap();
                    let mut line = Vec::new();
                    assert!(base.output.read_until(b'\n', &mut line).unwrap() > 0);
                    let reply = host::decode(&line);
                    assert_eq!(reply["id"], i + 1);
                    assert!(reply.get("error").is_none() && reply["result"]["isError"] != true);
                    let text = reply["result"]["structuredContent"]["value"]
                        .as_str()
                        .unwrap();
                    assert_eq!(text.len(), width);
                    assert_eq!(row[1], sha(text.as_bytes()));
                }
            } else {
                let (count, clipped, key) = execute(c, &mut new, &unpaged, batch);
                assert_eq!((count, clipped), (calls, 0));
                assert_eq!(token.get_or_insert(key.clone()), &key);
            }
            if r >= 3 {
                timings[k].push(now.elapsed().as_nanos() as u64);
            }
        }
    }
    let ns = timings.map(|mut v| {
        v.sort_unstable();
        [v[5], v[10]]
    });
    let paged = if batch {
        let budget = width + 4 + 16 * if repeat { 2 } else { width + 3 };
        let (pages, clipped, seal) = execute(c, &mut new, &entry(budget), true);
        assert_ne!(token.as_ref().unwrap(), &seal);
        assert!(clipped > 0 && pages > 1);
        json!([budget, pages, clipped, seal])
    } else {
        Value::Null
    };
    let mut bad = unpaged.clone();
    bad[3][0][1] = json!(sha(b"fault"));
    if repeat {
        for row in bad[3].as_array_mut().unwrap() {
            row[1] = json!(sha(b"fault"));
        }
    }
    let step = c.call(&bad);
    assert_eq!(step[0], 69);
    assert!(matches!(
        step[3]["params"]["name"].as_str(),
        Some("read" | "reads")
    ));
    let reply = new.call(&step[3]);
    let reject = json!([69, step[1], reply]);
    assert_eq!(c.call(&reject), json!([-1, 31, 0]));
    assert_eq!(c.call(&reject), json!([-1, 31, 0]));
    base.finish();
    new.finish();
    assert_eq!(host::history(&root), deals.as_bytes());
    assert!(fs::read(root.join("market.needs")).unwrap().is_empty());
    json!({"input":sha(deals.as_bytes()),"manifest":sha(&serde_json::to_vec(&manifest).unwrap()),"token":token,
        "calls":[n,calls],"checked":n,"paged":paged,"reject":2,"ns":ns,
        "faster":ns[1][0]*100<=ns[0][0]*97 && ns[1][1]*100<=ns[0][1]*103,
        "met":ns[0][0]/ns[1][0]>=1000})
}
