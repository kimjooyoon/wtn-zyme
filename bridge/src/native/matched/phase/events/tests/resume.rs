use super::*;
use serde_json::Value;

pub(super) fn read(dir: &Path, args: &[String], frame: &[u8]) -> R<Vec<u8>> {
    let before = fs::read(dir.join("market.deals")).unwrap();
    let mut out = vec![];
    let result = match frame[0] {
        121 => Host::read_pick(dir, args, frame, &mut out),
        _ => Host::read_history(dir, args, frame, &mut out),
    };
    assert_eq!(fs::read(dir.join("market.deals")).unwrap(), before);
    assert!(result.is_ok() || out.is_empty());
    result.map(|()| out)
}

pub(super) fn recover(plan: &Value, log: &[u8], cap: usize) -> (Vec<String>, Vec<u8>) {
    let shape = &plan[3];
    let i = if plan[1] == 121 { 2 } else { 1 };
    let args = vec![
        plan[2].as_str().unwrap().to_owned(),
        hex::encode(Sha256::digest(log)),
        log.len().to_string(),
        cap.to_string(),
        shape[i + 1].to_string(),
        shape[i + 2][0].to_string(),
        shape[i + 2][1].to_string(),
        shape[i].to_string(),
    ];
    (args, hex::decode(plan[4].as_str().unwrap()).unwrap())
}

#[test]
fn lost_view_uses_original_state_after_unrelated_append_and_fresh_grants() {
    for ranges in [
        json!([[7, 1], [0, 9, 0, 2]]),
        json!([[0, 2, 2, 5]]),
        json!([[0, 9, 0, 14]]),
    ] {
        let dir = Scratch::new();
        let path = dir.0.join("market.deals");
        let seed = b"deposit p 100\noffer c7 p 40\n";
        fs::write(&path, seed).unwrap();
        let (args, frame, ticket) = windows::build(seed, ranges.clone());
        let mut a = Agent::open(None).unwrap();
        let plan = a
            .request(&json!([64, 120, ticket, [128, ranges], 65536]))
            .unwrap();
        let (absent, packet) = recover(&plan, seed, 4096);
        assert_eq!(read(&dir.0, &absent, &packet).unwrap_err().0, 19);
        assert_eq!(
            Host::commit_windows(
                &dir.0,
                &args,
                &frame[..],
                Interrupt {
                    limit: 1,
                    written: 0
                }
            ),
            Err((21, 0))
        );
        let mut log = fs::read(&path).unwrap();
        let (old, _) = recover(&plan, &log, 4096);
        let expected = read(&dir.0, &old, &packet).unwrap();
        if packet[14] == 130 {
            let len = u16::from_le_bytes([frame[2], frame[3]]) as usize;
            let mut raw = packet[..12].to_vec();
            raw.extend(((len - 33) as u16).to_le_bytes());
            raw.push(127);
            raw.extend_from_slice(&frame[4 + 34..4 + len]);
            assert!(raw.len() > packet.len());
            assert_eq!(read(&dir.0, &old, &raw).unwrap(), expected);
        }
        let rows = serde_json::Deserializer::from_slice(&expected)
            .into_iter::<Value>()
            .collect::<Result<Vec<_>, _>>()
            .unwrap();
        assert!(rows.iter().all(|r| r["day"] == 1));
        assert!(rows.iter().any(|r| r["counts"]["offered"] == 1));
        log.extend(b"cancel c7 p\nday\n");
        fs::write(&path, &log).unwrap();
        assert_eq!(
            recovery::query(&dir.0, &ticket, 4096).unwrap()[2],
            json!([2])
        );
        assert_eq!(read(&dir.0, &old, &packet).unwrap_err().0, 4);
        let mut stale = old;
        stale[2] = log.len().to_string();
        assert_eq!(read(&dir.0, &stale, &packet).unwrap_err().0, 19);
        let (grant, _) = recover(&plan, &log, expected.len());
        assert_eq!(read(&dir.0, &grant, &packet).unwrap(), expected);
        assert_eq!(read(&dir.0, &grant[..7], &packet).unwrap_err().0, 18);
        for (i, invalid) in [
            (0, "0".repeat(64)),
            (1, "0".repeat(64)),
            (3, (expected.len() - 1).to_string()),
            (4, "2".into()),
            (5, "1".into()),
            (6, "7".into()),
            (7, (plan[3][1].as_u64().unwrap() - 1).to_string()),
            (7, "033554432".into()),
            (7, "33554433".into()),
        ] {
            let mut bad = grant.clone();
            bad[i] = invalid;
            assert!(read(&dir.0, &bad, &packet).is_err(), "{i}");
        }
        for i in 0..packet.len() {
            let mut changed = packet.clone();
            changed[i] ^= 1;
            assert!(read(&dir.0, &grant, &changed).is_err(), "{i}");
        }
        for i in 0..packet.len() {
            let mut out = vec![];
            assert!(
                Host::read_history(&dir.0, &grant, &packet[..i], &mut out).is_err()
                    && out.is_empty()
            );
        }
        log[10] = b'9';
        fs::write(&path, &log).unwrap();
        let (fresh, _) = recover(&plan, &log, 4096);
        assert!(read(&dir.0, &fresh, &packet).is_err());
    }
}

#[test]
fn mixed_seals_and_selected_views_replay_every_cut_including_skipped_cuts() {
    mixed(128)
}

#[test]
fn programs_and_legacy_windows_keep_distinct_seals_even_with_identical_ranges() {
    mixed(131)
}

fn mixed(last: u8) {
    let d = Scratch::new();
    let file = d.0.join("market.deals");
    let mut a = Agent::open(None).unwrap();
    let mut log = b"deposit p 200\noffer c7 p 50\n".to_vec();
    fs::write(&file, &log).unwrap();
    let mut selectors = vec![];
    let mut tickets = vec![];
    let mut views = vec![];
    for i in 0..5 {
        let mut reply = vec![];
        let (words, bytes, ticket) = if i == 1 {
            selectors.push(json!([7, [[7, 1, 2, 1]]]));
            recovery::build(&log, 9)
        } else {
            let ranges = if i == 0 {
                json!([[0, 2, 2, 5]])
            } else {
                json!([[0, 9], [6, 3, 0, 2]])
            };
            let op = if i >= 3 { last } else { 128 };
            selectors.push(json!([op, ranges]));
            windows::prepare(op, &log, ranges)
        };
        let ok = if i == 1 {
            Host::commit_events(&d.0, &words, &bytes[..], &mut reply)
        } else if i >= 3 && last == 131 {
            Host::commit_window_program(&d.0, &words, &bytes[..], &mut reply)
        } else {
            Host::commit_windows(&d.0, &words, &bytes[..], &mut reply)
        };
        assert_eq!(ok, Ok(true));
        views.push(reply[reply.iter().position(|b| *b == 10).unwrap() + 1..].to_vec());
        tickets.push(ticket);
        log = fs::read(&file).unwrap();
        if i == 2 {
            log.extend(b"cancel c7 p\n");
            fs::write(&file, &log).unwrap();
        }
    }
    let joined = a.request(&json!([64, 117, tickets])).unwrap();
    let full = a
        .request(&json!([64, 120, joined, selectors, 65536]))
        .unwrap();
    assert_eq!(full[3][1], 57);
    let (grant, raw) = recover(&full, &log, 4096);
    assert_eq!(read(&d.0, &grant, &raw).unwrap(), views.concat());
    assert_eq!(&raw[raw.len() - 2..], &[0, 0]);
    let pick = a
        .request(&json!([64, 121, joined, selectors, [0, 2, -1], 65536]))
        .unwrap();
    let (mut subset, frame) = recover(&pick, &log, 4096);
    assert_eq!(
        read(&d.0, &subset, &frame).unwrap(),
        [&views[0][..], &views[2], &views[4]].concat()
    );
    assert!(read(&d.0, &grant, &frame).is_err());
    subset[7] = "40".into();
    assert_eq!(read(&d.0, &subset, &frame).unwrap_err().0, 18);
    if last == 131 {
        let mut swapped = selectors.clone();
        swapped[3][0] = json!(128);
        let wrong = a
            .request(&json!([64, 121, joined, swapped, [0, 2, -1], 65536]))
            .unwrap();
        let (fresh, body) = recover(&wrong, &log, 4096);
        assert_eq!(read(&d.0, &fresh, &body).unwrap_err().0, 31);
    }
    selectors[1] = json!([1, [[7, 1, 2, 1]]]);
    let bad = a
        .request(&json!([64, 121, joined, selectors, [0, 2, -1], 65536]))
        .unwrap();
    let (mut scope, body) = recover(&bad, &log, 4096);
    scope[4] = "7".into();
    assert_eq!(read(&d.0, &scope, &body).unwrap_err().0, 31);
}
