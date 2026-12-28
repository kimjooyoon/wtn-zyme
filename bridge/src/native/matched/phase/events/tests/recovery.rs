use super::*;
use serde_json::Value;

pub(super) fn build(before: &[u8], sum: u64) -> (Vec<String>, Vec<u8>, Value) {
    let src = json!([2, [[0, 1, [112]], [1, 0], [5, 1, [0, 1]], [5, 17, []]]]);
    let mut a = Agent::open(None).unwrap();
    let key = a.request(&json!([45, src])).unwrap();
    let data = format!("deposit p {sum}\nday\n");
    let approved: [u8; 32] = Sha256::digest(data.as_bytes()).into();
    let pin = hex::encode(Sha256::digest(before));
    let q = json!([64, 114, pin, key[1], src, [sum], 7, [[7, 1, 2, 1]], 0]);
    let prepared = a.prepare_commit(&q).unwrap();
    let ticket = prepared.recovery(before.len() as u64, &approved).unwrap();
    let seal = prepared.header()[1][3].as_str().unwrap().to_owned();
    let frame = prepared
        .release(&revision(&seal).unwrap(), MAX_FRAME)
        .unwrap();
    let mut args = vec![pin, seal, hex::encode(approved)];
    args.extend([524287, 4096, 1048576, 7, 7, 8].map(|n| n.to_string()));
    (args, frame, ticket)
}

pub(super) fn query(root: &Path, ticket: &Value, max: u64) -> R<Value> {
    let args = [ticket[2].as_str().unwrap().to_owned(), max.to_string()];
    let mut out = Vec::new();
    let input = serde_json::to_vec(&ticket[3]).unwrap();
    let r = Host::observe_events(root, &args, &input[..], &mut out);
    if r.is_err() {
        assert!(out.is_empty())
    }
    r?;
    Ok(serde_json::from_slice(&out).unwrap())
}

#[test]
fn uncertain_then_newer_and_competing_writes_never_retry_or_invent_an_owner() {
    let seed = b"deposit p 11\n";
    let (args, frame, t) = build(seed, 30);
    let (_, _, other) = build(seed, 31);
    let d = Scratch::new();
    let file = d.0.join("market.deals");
    assert!(query(&d.0, &t, 500).is_err());
    assert!(!file.exists());
    fs::write(&file, seed).unwrap();
    assert_eq!(query(&d.0, &t, 500).unwrap()[2], json!([0]));
    assert_eq!(
        Host::commit_events(
            &d.0,
            &args,
            &frame[..],
            Interrupt {
                limit: 2,
                written: 0
            }
        ),
        Err((21, 0))
    );
    let mid = fs::read(&file).unwrap();
    assert_eq!(query(&d.0, &t, 500).unwrap()[2], json!([1]));
    assert_eq!(query(&d.0, &other, 500).unwrap()[2], json!([3]));
    let (b, g, second) = build(&mid, 31);
    assert_eq!(
        Host::commit_events(&d.0, &b, &g[..], std::io::sink()),
        Ok(true)
    );
    let post = fs::read(&file).unwrap();
    let chain = Agent::open(None)
        .unwrap()
        .request(&json!([64, 117, [t, second]]))
        .unwrap();
    let seen = query(&d.0, &chain, post.len() as u64).unwrap();
    assert_eq!(seen[2], json!([2, 1]));
    assert_eq!(seen[3], hex::encode(Sha256::digest(&post)));
    assert_eq!(seen[4], post.len());
    assert_eq!(seen[5], post.len());
    assert_eq!(
        seen[6],
        json!({"attribution":null,"authority":[],"dispatch":false,"durability":null,"retry":false})
    );
    assert_eq!(query(&d.0, &chain, 500).unwrap(), seen);
    assert_eq!(query(&d.0, &chain, post.len() as u64 - 1), Err((4, 0)));
    assert_eq!(fs::read(&file).unwrap(), post);
    let mut wrong = chain.clone();
    wrong[2] = t[2].clone();
    assert_eq!(query(&d.0, &wrong, 500), Err((31, 0)));
    let mut changed = post.clone();
    changed[10] = b'2';
    fs::write(&file, &changed).unwrap();
    assert_eq!(query(&d.0, &chain, 500).unwrap()[2], json!([3, 3]));
    assert_eq!(fs::read(&file).unwrap(), changed);
    for bad in [
        b"deposit p 12".as_slice(),
        b"key a 1234\n",
        b"not a record\n",
    ] {
        fs::write(&file, bad).unwrap();
        assert!(query(&d.0, &chain, 500).is_err());
        assert_eq!(fs::read(&file).unwrap(), bad);
    }
}

#[test]
fn same_preimage_race_yields_one_matching_window_at_most() {
    let d = Scratch::new();
    let file = d.0.join("market.deals");
    fs::write(&file, b"").unwrap();
    let jobs = [build(b"", 10), build(b"", 11)];
    let barrier = std::sync::Barrier::new(3);
    let call = |i: usize| {
        let (grant, packet, _) = &jobs[i];
        barrier.wait();
        Host::commit_events(&d.0, grant, &packet[..], std::io::sink())
    };
    let results = std::thread::scope(|s| {
        let first = s.spawn(|| call(0));
        let second = s.spawn(|| call(1));
        barrier.wait();
        [first.join().unwrap(), second.join().unwrap()]
    });
    let bytes = fs::read(&file).unwrap();
    assert_eq!(results.iter().filter(|v| **v == Ok(true)).count(), 1);
    for (i, r) in results.iter().enumerate() {
        assert_eq!(
            query(&d.0, &jobs[i].2, 500).unwrap()[2],
            if *r == Ok(true) {
                json!([1])
            } else {
                json!([3])
            }
        );
    }
    assert_eq!(fs::read(&file).unwrap(), bytes);
}
