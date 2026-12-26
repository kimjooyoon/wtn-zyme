mod cases;
mod oracle;
mod wire;
mod witness;

use cases::{ALT, REV, context_size, silent};
use oracle::{Saved, Verdict, frame, packet};
use serde_json::{Value, json, to_vec};
use std::{env, path::Path};
use wire::{Wire, sha};

fn source(host: &mut Wire) -> Value {
    let page =
        host.ask(json!([52,{"call":"impact","args":["source"],"remaining":16384,"tokens":2048}]));
    assert_eq!(page[0], 52);
    assert!(page[1]["next"].is_null());
    page[1]["data"].clone()
}

fn preload(host: &mut Wire) -> Value {
    assert_eq!(source(host), json!(["no_receipt"]));
    let info = host.ask(json!([59, [189], 2048]));
    assert_eq!(
        info[1]["data"],
        json!([
            [189, "synthetic", "revision", "rows"],
            [
                "delivery0_end",
                "green0_from",
                "offer1_start",
                "offer1_end",
                "delivery1_end",
                "green1_from"
            ],
            ["before", "at_end", "after"]
        ])
    );
    let trial = host.ask(json!([60, "ordered_reuse", REV, [silent(2)]]));
    assert_eq!(
        trial,
        packet(&json!(REV), &json!([silent(2)]), Ok([0, 0, 1]))
    );
    assert_eq!(source(host), json!(["no_receipt"]));
    let meta = json!([
        ALT,
        "c".repeat(64),
        [1, "cpu", "host", "system", "rust", 1, 1],
        "run",
        "job"
    ]);
    let data = json!({"totals":[0,0,4]});
    let stamp = host.ask(json!([60, meta, [[16, data]]]));
    assert_eq!(stamp[0], 60);
    assert_eq!(stamp[1], sha(&to_vec(&stamp[2]).unwrap()));
    let expected = json!([
        stamp[1],
        stamp[2][0],
        meta,
        [[16, sha(&to_vec(&data).unwrap())]]
    ]);
    assert_eq!(source(host), expected);
    expected
}

fn bytes(items: &[Value]) -> Vec<Vec<u8>> {
    items.iter().map(|v| to_vec(v).unwrap()).collect()
}

fn controls(revision: &str, raw: &[Vec<u8>], receipt: &Value, saved: &Saved<'_>) -> usize {
    let mut n = 0;
    for field in 0..7 {
        let mut fake = receipt.clone();
        fake[1][field] = match field {
            0 => json!(190),
            1 => json!("observed"),
            2 => json!(ALT),
            3 => json!("0".repeat(64)),
            4 => json!(3),
            5 => json!([1, 0, 1]),
            _ => json!("attributed"),
        };
        assert!(Saved::bind(revision, raw, &fake).is_none());
        n += 1;
    }
    let mut spaced = raw.to_vec();
    spaced[1].insert(1, b' ');
    assert!(Saved::bind(revision, &spaced, receipt).is_some());
    assert!(saved.resume(revision, &spaced).is_none());
    assert!(saved.resume(ALT, raw).is_none());
    let mut reordered = raw.to_vec();
    reordered.reverse();
    assert!(saved.resume(revision, &reordered).is_none());
    assert!(Saved::bind(revision, &reordered, receipt).is_none());
    let mut corrupted = raw.to_vec();
    corrupted.push(b"[]x".to_vec());
    assert!(saved.resume(revision, &corrupted).is_none());
    n + 5
}

fn query(host: &mut Wire, rev: &Value, body: &Value, direct: &Value, result: Verdict) -> bool {
    let page = host.ask(json!([59, [189, rev, body], 2048]));
    assert_eq!(page[0], 59);
    let row = &page[1];
    if context_size(rev, body) > 1 << 18 {
        assert_eq!(row["fault"], 4);
        assert!(row["data"].is_null());
        return false;
    }
    match result {
        Ok(_) => {
            assert_eq!(row["n"], 1);
            assert!(row["next"].is_null() && row["fault"].is_null());
            assert_eq!(row["data"], json!([direct[1]]));
        }
        Err((code, pos)) => {
            assert!(row["data"].is_null());
            assert_eq!(row["at"], pos);
            assert_eq!(row["fault"], if code == 27 { "shape" } else { "integrity" });
        }
    }
    true
}

fn main() {
    let selected = env::args()
        .nth(1)
        .filter(|s| !s.is_empty())
        .map(|s| s.parse::<usize>().unwrap());
    let trace = env::var_os("ORDERED_TRACE");
    let mut kernel = witness::Kernel::default();
    let mut host = Wire::open();
    let seed = preload(&mut host);
    let pre = json!([silent(0), silent(1)]);
    let prior = host.ask(json!([60, "ordered_reuse", REV, pre]));
    let raw = bytes(pre.as_array().unwrap());
    let saved = Saved::bind(REV, &raw, &prior).unwrap();
    let rejected = controls(REV, &raw, &prior, &saved);
    let long = vec![to_vec(&silent(0)).unwrap(); 4095];
    let mut checkpoint = None;
    let mut stats = [0usize; 3];
    let mut hits = [0usize; 3];
    let mut indexed = 0;
    let mut prefix_rows = 0;
    let mut suffix_rows = 0;
    let mut large = 0;
    let mut evidence = Value::Null;
    let all = cases::cases();
    let mut pins = vec![];
    for (id, (rev, body)) in all.iter().enumerate() {
        let result = frame(rev, body);
        let direct = host.ask(json!([60, "ordered_reuse", rev, body]));
        assert_eq!(direct, packet(rev, body, result), "{id}");
        assert_eq!(source(&mut host), seed, "{id}");
        let same = query(&mut host, rev, body, &direct, result);
        indexed += usize::from(same);
        assert_eq!(source(&mut host), seed, "{id}");
        let left = host.ask(json!([59, [190], 2048]));
        assert_eq!(
            left[1]["data"][0],
            json!([190, "integration", "observed", 4, "events"])
        );
        let bin = match result {
            Ok(_) => 0,
            Err((27, _)) => 1,
            Err((31, _)) => 2,
            _ => unreachable!(),
        };
        stats[bin] += 1;
        let items = body.as_array().map_or(&[][..], Vec::as_slice);
        let records = bytes(items);
        let (cache, width, prefix) = if items.len() >= long.len() {
            large += 1;
            if checkpoint.is_none() {
                assert_eq!(records, long);
                checkpoint = Some(Saved::bind(REV, &long, &direct).unwrap());
            }
            (
                checkpoint.as_ref().unwrap(),
                long.len(),
                items[..long.len()].iter().all(|v| *v == silent(0)),
            )
        } else {
            (
                &saved,
                raw.len(),
                items.starts_with(pre.as_array().unwrap()),
            )
        };
        let key = rev == REV && prefix;
        let resumed_result = cache.resume(rev.as_str().unwrap_or_default(), &records);
        assert_eq!(resumed_result, key.then_some(result), "{id}");
        if key {
            hits[bin] += 1;
            prefix_rows += width;
            suffix_rows += items.len() - width;
        }
        if trace.is_some() {
            kernel.record(rev, body, &direct);
        }
        if selected == Some(id) {
            evidence = json!([
                id,
                items.len(),
                sha(&to_vec(&json!([rev, body])).unwrap()),
                direct,
                same,
                key
            ]);
        }
        if id == 0 || id == 1 || id == 20 {
            pins.push(direct[1].clone());
        }
    }
    assert_eq!(pins[0][3], pins[1][3]);
    assert_ne!(pins[0][2], pins[1][2]);
    assert_eq!(pins[0][5], pins[2][5]);
    assert_ne!(pins[0][3], pins[2][3]);
    assert!(selected.is_none() || !evidence.is_null());
    if let Some(path) = trace {
        kernel.write(Path::new(&path));
    }
    let calls = host.calls;
    drop(host);
    println!(
        "{}",
        json!({"cases":all.len(),"direct":stats,"query":indexed,"budget":all.len()-indexed,
        "large":large,"source_checks":all.len()*2+3,"consumer_checks":all.len(),
        "resume":hits,"prefix_rows":prefix_rows,"suffix_rows":suffix_rows,"rejected":rejected,"calls":calls,"evidence":evidence})
    );
}
