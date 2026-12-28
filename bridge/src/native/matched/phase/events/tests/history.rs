use super::*;
use serde_json::Value;

fn args(key: &Value, ledger: &[u8], cap: usize) -> [String; 7] {
    [
        key.as_str().unwrap().into(),
        hex::encode(Sha256::digest(ledger)),
        ledger.len().to_string(),
        cap.to_string(),
        "7".into(),
        "7".into(),
        "8".into(),
    ]
}

fn views(tickets: &[Value]) -> (Value, Vec<u8>) {
    let mut a = Agent::open(None).unwrap();
    let join = a.request(&json!([64, 117, tickets])).unwrap();
    let spec = vec![json!([7, [[7, 1, 2, 1]]]); tickets.len()];
    let layout = a.request(&json!([64, 120, join, spec, 65536])).unwrap();
    (
        join[2].clone(),
        hex::decode(layout[4].as_str().unwrap()).unwrap(),
    )
}

fn observe(root: &Path, grant: &[String], frame: &[u8]) -> R<Vec<u8>> {
    let mut out = vec![];
    let r = Host::read_history(root, grant, frame, &mut out);
    if r.is_err() {
        assert!(out.is_empty())
    }
    r.map(|()| out)
}

#[test]
fn recovered_snapshots_are_exact_across_gaps_reopens_and_later_writes() {
    let d = Scratch::new();
    let path = d.0.join("market.deals");
    let mut ledger = b"deposit p 100\noffer c7 p 40\n".to_vec();
    fs::write(&path, &ledger).unwrap();
    let mut tickets = Vec::new();
    let mut expected = Vec::new();
    for amount in [9, 8, 7] {
        let (grant, frame, ticket) = recovery::build(&ledger, amount);
        let mut out = vec![];
        assert!(Host::commit_events(&d.0, &grant, &frame[..], &mut out).unwrap());
        let (_, body) = out.split_at(out.iter().position(|&x| x == 10).unwrap() + 1);
        expected.extend_from_slice(body);
        tickets.push(ticket);
        ledger = fs::read(&path).unwrap();
        if amount == 9 {
            ledger.extend_from_slice(b"cancel c7 p\n");
        }
        ledger.extend_from_slice(b"day\n");
        fs::write(&path, &ledger).unwrap();
    }
    let (key, frame) = views(&tickets);
    let grant = args(&key, &ledger, expected.len());
    assert_eq!(observe(&d.0, &grant, &frame).unwrap(), expected);
    assert_eq!(observe(&d.0, &grant, &frame).unwrap(), expected);
    assert_eq!(fs::read(&path).unwrap(), ledger);
    for (j, v) in [
        (0, "01".repeat(32)),
        (1, "02".repeat(32)),
        (2, (ledger.len() - 1).to_string()),
        (3, (expected.len() - 1).to_string()),
        (4, "6".to_owned()),
        (5, "8".to_owned()),
        (6, "7".to_owned()),
    ] {
        let mut deny = grant.clone();
        deny[j] = v;
        assert!(observe(&d.0, &deny, &frame).is_err(), "{j}");
    }
    for i in 0..frame.len() {
        let mut corrupt = frame.clone();
        corrupt[i] ^= 1;
        assert!(observe(&d.0, &grant, &corrupt).is_err(), "byte {i}");
        assert!(observe(&d.0, &grant, &frame[..i]).is_err());
    }
    assert!(observe(&d.0, &grant, &[frame.clone(), vec![0]].concat()).is_err());
    assert_eq!(fs::read(&path).unwrap(), ledger);
    for n in 0..ledger.len() - 4 {
        fs::write(&path, &ledger[..n]).unwrap();
        assert!(observe(&d.0, &args(&key, &ledger[..n], expected.len()), &frame).is_err());
    }
    let end = ledger.len() - 4;
    let mut changed = ledger[..end].to_owned();
    changed[end - 6] = b'6';
    fs::write(&path, &changed).unwrap();
    assert!(observe(&d.0, &args(&key, &changed, expected.len()), &frame).is_err());
    assert_eq!(fs::read(&path).unwrap(), changed);
}

#[test]
fn a_current_head_does_not_authorize_invalid_or_signed_history() {
    let d = Scratch::new();
    let path = d.0.join("market.deals");
    let (_, _, ticket) = recovery::build(b"", 8);
    let (key, frame) = views(&[ticket]);
    let ledger = b"deposit p 8\nday\n";
    assert!(observe(&d.0, &args(&key, ledger, 4096), &frame).is_err());
    assert!(!path.exists());
    for suffix in [
        "invalid\n",
        "day",
        "key p a\n",
        &format!("day ~{}\n", "00".repeat(64)),
    ] {
        let data = [ledger.as_slice(), suffix.as_bytes()].concat();
        fs::write(&path, &data).unwrap();
        assert!(observe(&d.0, &args(&key, &data, 4096), &frame).is_err());
        assert_eq!(fs::read(&path).unwrap(), data);
    }
}

#[test]
fn selected_history_checks_unselected_appends_and_never_exposes_a_partial_answer() {
    use wtn_zyme::book::fused::history::pick::Selection;
    let d = Scratch::new();
    let path = d.0.join("market.deals");
    let mut ledger = b"deposit p 100\noffer c7 p 40\n".to_vec();
    fs::write(&path, &ledger).unwrap();
    let mut tickets = vec![];
    let mut views = vec![];
    let mut starts = vec![];
    for amount in [9, 8, 7, 6] {
        let (grant, frame, ticket) = recovery::build(&ledger, amount);
        starts.push(ledger.len());
        let mut out = vec![];
        assert!(Host::commit_events(&d.0, &grant, &frame[..], &mut out).unwrap());
        views.push(out[out.iter().position(|&c| c == 10).unwrap() + 1..].to_vec());
        tickets.push(ticket);
        ledger = fs::read(&path).unwrap();
        if amount == 9 {
            ledger.extend_from_slice(b"cancel c7 p\n");
        }
        ledger.extend_from_slice(b"day\n");
        fs::write(&path, &ledger).unwrap();
    }
    let mut a = Agent::open(None).unwrap();
    let join = a.request(&json!([64, 117, tickets])).unwrap();
    let original = revision(join[2].as_str().unwrap()).unwrap();
    let call = |grant: &[String], frame: &[u8]| -> R<Vec<u8>> {
        let mut bytes = vec![];
        let reply = Host::read_pick(&d.0, grant, frame, &mut bytes);
        if reply.is_err() {
            assert!(bytes.is_empty())
        }
        reply.map(|()| bytes)
    };
    for bits in 1..16 {
        let positions = (0..4)
            .filter(|i| bits & (1 << i) != 0)
            .collect::<Vec<i64>>();
        let subset = Selection::new(4, &positions).unwrap();
        let grant = json!(hex::encode(subset.grant(&original)));
        let reply = a
            .request(&json!([
                64,
                121,
                join,
                [7, [[7, 1, 2, 1]]],
                positions,
                65536
            ]))
            .unwrap();
        assert_eq!(grant, reply[2]);
        let frame = hex::decode(reply[4].as_str().unwrap()).unwrap();
        let want = positions
            .iter()
            .flat_map(|&i| views[i as usize].iter().copied())
            .collect::<Vec<_>>();
        let host = args(&grant, &ledger, want.len());
        assert_eq!(call(&host, &frame).unwrap(), want);
        assert!(observe(&d.0, &host, &frame).is_err());
        for (i, wrong) in [
            (0, join[2].as_str().unwrap().to_owned()),
            (1, "0".repeat(64)),
            (2, (ledger.len() - 1).to_string()),
            (3, (want.len() - 1).to_string()),
            (4, "6".into()),
            (5, "8".into()),
            (6, "7".into()),
        ] {
            let mut bad = host.clone();
            bad[i] = wrong;
            assert!(call(&bad, &frame).is_err(), "{i}");
        }
        if bits == 2 {
            for i in 0..frame.len() {
                let mut bad = frame.clone();
                bad[i] ^= 1;
                assert!(call(&host, &bad).is_err(), "byte {i}");
                assert!(call(&host, &frame[..i]).is_err());
            }
            let mut extra = frame.clone();
            extra.push(0);
            assert!(call(&host, &extra).is_err());
            for &i in &[0, 2, 3] {
                let mut damaged = ledger.clone();
                let at = starts[i] + b"deposit p ".len();
                assert_eq!(damaged[at], b'9' - i as u8);
                damaged[at] = b'5';
                fs::write(&path, &damaged).unwrap();
                let actual = args(&grant, &damaged, want.len());
                assert!(call(&actual, &frame).is_err());
                assert_eq!(fs::read(&path).unwrap(), damaged);
                fs::write(&path, &ledger).unwrap();
            }
        }
        assert_eq!(fs::read(&path).unwrap(), ledger);
    }
}
