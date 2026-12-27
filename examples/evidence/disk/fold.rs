use super::*;
use wtn_zyme::book::Book;

fn trial(tail: bool, count: usize) -> Value {
    let mut events = vec![];
    let mut doc = Book::<64, true>::default();
    for (a, start) in [(1, 10000), (65, 20000)] {
        events.push([2, a, 0, 5000]);
        for id in start..start + 11 {
            events.push([5, a, id, 16]);
        }
    }
    for &event in &events {
        assert_eq!(doc.apply(event).unwrap()[0], 1);
    }
    let rows = text(&events);
    let mut queries = String::new();
    let n = if tail { 259 } else { 2053 };
    let ids: Vec<_> = (0..n)
        .map(|i| {
            let actor = if i % 2 == 0 { 1 } else { 65 };
            let cursor = if tail && i == n - 1 {
                10005
            } else {
                [1, 2, 10, 20, 100, 200, 1000, 2000, 10000, 20000][i % 10]
            };
            writeln!(queries, "balance a{actor} c{cursor}").unwrap();
            (actor, Some(cursor))
        })
        .collect();
    let period = doc.holdings().period(ids.iter().copied());
    assert_eq!(period, (!tail).then_some(2));
    let query = queries.as_bytes();
    let stage = Stage::new();
    let root = stage.dir("subject");
    let ack = add(&root, &rows);
    check_bytes(&history(&root), &rows);
    let oracle = snapshot(&root, query);
    let subject = json!([
        if tail { "tail" } else { "period" },
        n,
        period,
        digest(&[&rows, &ack, query, &oracle])
    ]);
    let mut costs = Vec::with_capacity(count);
    for i in 0..count {
        let mut samples = [[0u64; 2]; 3];
        for (metric, rss) in [false, true].into_iter().enumerate() {
            for j in 0..3 {
                let side = (i + j) % 3;
                let mut cmd = match side {
                    0 => wtn(&root, "snapshot"),
                    _ => bridge(&root, [0, 73, 75][side], false),
                };
                let (reply, cost) = observe(&mut cmd, query, rss);
                check_bytes(&oracle, &reply);
                check_bytes(&history(&root), &rows);
                samples[side][metric] = cost;
            }
        }
        costs.push(json!([i, i % 3, samples]));
    }
    json!([subject, costs])
}

pub(crate) fn collect(count: usize) -> Value {
    json!([trial(false, count), trial(true, count)])
}
