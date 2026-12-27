use super::*;
use wtn_zyme::book::cycle::Cycle;

fn trial(c: &mut Channel, samples: usize, n: usize, packed: bool) -> (Value, Value) {
    let pattern = [(1_u16, None), (65, Some(0)), (65535, Some(65535))];
    let rows = text(&vec![
        [2, 1, 0, 60],
        [3, 65, 0, 40],
        [2, 65535, 0, 20],
        [5, 1, 1, 15],
        [5, 65, 32, 10],
        [5, 65535, 65535, 20],
    ]);
    let p = pattern.len();
    let source = json!([64, 77, n, [[1], [65, 0], [65535, 65535]]]);
    let build = c.call(&source);
    assert_eq!(&build.as_array().unwrap()[..4], &[64, 77, n, p]);
    let code = hex::decode(build[4].as_str().unwrap()).unwrap();
    let mut queries = String::new();
    for (id, cursor) in pattern.into_iter().cycle().take(n) {
        write!(queries, "balance a{id}").unwrap();
        if let Some(from) = cursor {
            write!(queries, " c{from}").unwrap();
        }
        queries.push('\n');
    }
    let parsed = Cycle::parse(&code).unwrap();
    assert!(parsed.queries().eq(pattern.into_iter().cycle().take(n)));
    let query = queries.as_bytes();
    let stage = Stage::new();
    let root = stage.dir("subject");
    let ack = add(&root, &rows);
    check_bytes(&history(&root), &rows);
    let oracle = snapshot(&root, query);
    let mut request = serde_json::to_vec(&source).unwrap();
    request.push(b'\n');
    let subject = json!([
        if n == p { "once" } else { "repeat" },
        n,
        p,
        digest(&[&rows, &ack, query, &oracle, &request, &code])
    ]);
    let mut packet = Vec::new();
    let mut witness = Value::Null;
    let mut extra = Vec::with_capacity(samples);
    if packed {
        let mut task = source;
        task[1] = json!(98);
        let plan = c.call(&task);
        assert_eq!(plan, json!([64, 98, 98, n, p, build[4], false]));
        let mut prompt = serde_json::to_vec(&task).unwrap();
        prompt.push(b'\n');
        packet = run(&mut bridge(&root, 98, false), &code);
        assert!(packet.len() < oracle.len());
        check_bytes(&history(&root), &rows);
        witness = digest(&[&prompt, &packet, &oracle]);
    }
    let mut costs = Vec::with_capacity(samples);
    for i in 0..samples {
        let mut row = [[0u64; 2]; 3];
        let mut stages = [[0u64; 2]; 2];
        for (metric, rss) in [false, true].into_iter().enumerate() {
            let first = packed && i % 2 == 0;
            for slot in 0..(3 + usize::from(packed)) {
                if packed && slot == (if first { 0 } else { 3 }) {
                    let (wire, cost) = observe(&mut bridge(&root, 98, false), &code, rss);
                    stages[0][metric] = cost;
                    check_bytes(&packet, &wire);
                    let mut decoder = local(&root, "wtn-zyme-bridge");
                    decoder
                        .args(["99", "0"])
                        .arg(n.to_string())
                        .arg(oracle.len().to_string());
                    let (reply, cost) = observe(&mut decoder, &wire, rss);
                    stages[1][metric] = cost;
                    check_bytes(&oracle, &reply);
                    check_bytes(&history(&root), &rows);
                    continue;
                }
                let j = slot - usize::from(first);
                let side = (i + j) % 3;
                let (mut cmd, bytes) = match side {
                    0 => (wtn(&root, "snapshot"), query),
                    1 => (bridge(&root, 75, false), query),
                    _ => (bridge(&root, 77, false), code.as_slice()),
                };
                let (reply, cost) = observe(&mut cmd, bytes, rss);
                check_bytes(&oracle, &reply);
                check_bytes(&history(&root), &rows);
                row[side][metric] = cost;
            }
        }
        if packed {
            extra.push(json!([i, i % 2, stages]));
        }
        costs.push(json!([i, i % 3, row]));
    }
    (json!([subject, costs]), json!([witness, extra]))
}

pub(crate) fn collect(c: &mut Channel, samples: usize) -> Value {
    json!([
        trial(c, samples, 4099, false).0,
        trial(c, samples, 3, false).0
    ])
}

pub(crate) fn joint(c: &mut Channel, samples: usize) -> (Value, Value) {
    let (repeat, packed) = trial(c, samples, 4099, true);
    (json!([repeat, trial(c, samples, 3, false).0]), packed)
}
