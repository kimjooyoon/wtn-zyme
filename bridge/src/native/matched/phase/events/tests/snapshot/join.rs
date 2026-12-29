use super::*;
fn replay(d: &Path, args: &[String], data: &[u8]) -> R<Vec<u8>> {
    let file = d.join("market.deals");
    let before = fs::read(&file).unwrap();
    let mut out = Vec::new();
    let r = Host::read_join(d, args, data, &mut out);
    assert_eq!(fs::read(file).unwrap(), before);
    assert!(r.is_ok() || out.is_empty());
    r.map(|()| out)
}
fn prefix(mut quote: Value) -> Vec<u8> {
    let read = if quote[1] == 143 {
        &mut quote[3]
    } else {
        &mut quote
    };
    let bytes = hex::decode(read[3][4].take().as_str().unwrap()).unwrap();
    [format!("{quote}\n").into_bytes(), bytes].concat()
}
#[test]
fn join_restores_all_approved_views_after_restart_and_holds_on_a_bad_last_cut() {
    let d = Scratch::new();
    let file = d.0.join("market.deals");
    let mut log = SEED.to_vec();
    fs::write(&file, &log).unwrap();
    let mut a = Agent::open(None).unwrap();
    let src = json!([2, [[0, 1, [112]], [1, 0], [5, 1, [0, 1]], [5, 17, []]]]);
    let key = a.request(&json!([45, src])).unwrap();
    let mut reads = vec![];
    let mut tickets = vec![];
    let mut selectors = vec![];
    let mut packed = vec![];
    let mut views = vec![];
    let mut absent = vec![];
    for (i, ids) in ["c7 c3 c3 c0", "c7 c3 c3 c0", "c0 c3 c7 c7"]
        .iter()
        .enumerate()
    {
        if i == 1 {
            log.extend(b"cancel c7 p\nday\n");
            fs::write(&file, &log).unwrap();
        }
        let q = source(ids);
        let (mut g, frame, ticket) = windows::prepare(142, &log, q.clone());
        g[6] = "7".to_owned();
        let head = a
            .request(&json!([
                64,
                143,
                g[0],
                key[1],
                src,
                [30],
                q,
                log.len(),
                g[2],
                8192
            ]))
            .unwrap();
        assert_eq!(head[3][2], ticket);
        let row = if i == 1 { head[3].clone() } else { head };
        packed.push(prefix(row.clone()));
        reads.push(row);
        tickets.push(ticket);
        selectors.push(json!([142, q]));
        absent.clone_from(&log);
        let result = submit(&d.0, &g, &frame).unwrap();
        views.extend_from_slice(result.strip_prefix(b"{\"added\":2}\n").unwrap());
        log.extend(WRITE);
    }
    let manifest = a.request(&json!([64, 117, tickets])).unwrap();
    let plan = a
        .request(&json!([64, 120, manifest, selectors, 8192]))
        .unwrap();
    let joined = a.request(&json!([64, 146, reads, 8192])).unwrap();
    assert_eq!(joined[2], plan);
    assert_eq!(joined[3], 36);
    let wire = packed.concat();
    let args = |log: &[u8]| {
        let (mut g, _) = recover(&plan, log, views.len());
        g.insert(0, "3".into());
        g
    };
    let old = args(&log);
    assert_eq!(replay(&d.0, &old, &wire).unwrap(), views);
    log.extend(b"day\ndeposit p 1\n");
    fs::write(&file, &log).unwrap();
    assert!(replay(&d.0, &old, &wire).is_err());
    let grant = args(&log);
    assert_eq!(replay(&d.0, &grant, &wire).unwrap(), views);
    let (regular, packet) = recover(&plan, &log, views.len());
    assert_eq!(read(&d.0, &regular, &packet).unwrap(), views);
    for (i, s) in [
        (0, "2".into()),
        (0, "03".into()),
        (1, "00".repeat(32)),
        (1, tickets[0][2].as_str().unwrap().into()),
        (2, "01".repeat(32)),
        (3, (log.len() - 1).to_string()),
        (4, (views.len() - 1).to_string()),
        (5, "1".into()),
        (6, "1".into()),
        (7, "6".into()),
        (8, "35".into()),
    ] {
        let mut bad = grant.clone();
        bad[i] = s;
        assert!(replay(&d.0, &bad, &wire).is_err(), "{i}");
    }
    assert!(replay(&d.0, &grant[..8], &wire).is_err());
    let mut wrong = packed.clone();
    let n = wrong[2].len();
    let k = wrong[0].len();
    wrong[2][n - 8..].copy_from_slice(&packed[0][k - 8..]);
    let mismatched = wrong.concat();
    assert_ne!(mismatched, wire);
    assert_eq!(replay(&d.0, &grant, &mismatched).unwrap_err().0, 31);
    for bad in [
        packed[..2].concat(),
        [wire.clone(), vec![0]].concat(),
        packed.into_iter().rev().flatten().collect(),
    ] {
        assert!(replay(&d.0, &grant, &bad).is_err());
    }
    fs::write(&file, &absent).unwrap();
    assert_eq!(replay(&d.0, &args(&absent), &wire).unwrap_err().0, 19);
}
#[test]
fn join_composes_snapshot_and_window_recoveries_with_full_logical_read_budget() {
    let d = Scratch::new();
    let file = d.0.join("market.deals");
    fs::write(&file, SEED).unwrap();
    let mut a = Agent::open(None).unwrap();
    let query = source("c7 c3 c3 c0");
    let ranges = json!([[7, 1], [0, 9, 0, 2]]);
    let (mut g, f, t) = windows::prepare(142, SEED, query.clone());
    g[6] = "7".into();
    submit(&d.0, &g, &f).unwrap();
    let log = fs::read(&file).unwrap();
    let (words, frame, t2) = windows::build(&log, ranges.clone());
    Host::commit_windows(&d.0, &words, &frame[..], Vec::new()).unwrap();
    let log = fs::read(&file).unwrap();
    let maps = json!([[142, query], [128, ranges]]);
    let mut input = Vec::new();
    for (i, rec) in [&t, &t2].iter().enumerate() {
        let plan = a.request(&json!([64, 120, rec, maps[i], 8192])).unwrap();
        input.extend(prefix(json!([64, 129, rec, plan, plan[3][1], false])));
    }
    let manifest = a.request(&json!([64, 117, [t, t2]])).unwrap();
    let plan = a.request(&json!([64, 120, manifest, maps, 8192])).unwrap();
    let (mut words, wire) = recover(&plan, &log, 8192);
    let expected = read(&d.0, &words, &wire).unwrap();
    words.insert(0, "2".to_owned());
    assert_eq!(replay(&d.0, &words, &input).unwrap(), expected);
    words[8] = "12".into();
    assert_eq!(replay(&d.0, &words, &input).unwrap_err().0, 18);
}

#[test]
fn joined_grants_cover_every_cut_in_both_orders() {
    for queries in [
        ["phase_counts c7 c4 c4\n", "phase_runs c3 c5\n"],
        ["phase_runs c3 c5\n", "phase_counts c7 c4 c4\n"],
    ] {
        let d = Scratch::new();
        let file = d.0.join("market.deals");
        let mut log = SEED.to_vec();
        fs::write(&file, &log).unwrap();
        let mut a = Agent::open(None).unwrap();
        let mut input = vec![];
        let mut receipts = vec![];
        let mut maps = vec![];
        let mut views = vec![];
        for query in queries {
            let (mut g, f, t) = windows::prepare(142, &log, json!(query));
            let map = json!([142, query]);
            let view = a.request(&json!([64, 120, t, map, 8192])).unwrap();
            g[6] = view[3][2].to_string();
            let result = submit(&d.0, &g, &f).unwrap();
            views.extend_from_slice(result.strip_prefix(b"{\"added\":2}\n").unwrap());
            log.extend(WRITE);
            input.extend(prefix(json!([64, 129, t, view, view[3][1], false])));
            receipts.push(t);
            maps.push(map);
        }
        let ticket = a.request(&json!([64, 117, receipts])).unwrap();
        let plan = a.request(&json!([64, 120, ticket, maps, 8192])).unwrap();
        let (mut grant, frame) = recover(&plan, &log, views.len());
        assert_eq!(grant[4..], ["5", "3", "7", "5"]);
        assert_eq!(read(&d.0, &grant, &frame).unwrap(), views);
        grant.insert(0, "2".into());
        for flags in 1..=7 {
            for lo in [0, 3, 4] {
                for hi in [6, 7, 65535] {
                    for charge in [None, Some(4), Some(5), Some(6)] {
                        let mut args = grant[..5].to_vec();
                        args.extend([flags, lo, hi].map(|n| n.to_string()));
                        args.extend(charge.map(|n| n.to_string()));
                        let got = replay(&d.0, &args, &input);
                        if flags & 5 == 5 && lo <= 3 && hi >= 7 && charge >= Some(5) {
                            assert_eq!(got.as_ref().unwrap(), &views);
                        } else {
                            assert_eq!(got.unwrap_err().0, 18);
                        }
                    }
                }
            }
        }
    }
}
