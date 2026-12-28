use super::*;

const LEDGER: &[u8] = b"deposit a5 20\noffer c7 a5 4\noffer c8 a5 4\ncancel c8 a5\n";

fn transaction() -> (Revision, Revision, Vec<u8>) {
    let rev = pin(b"");
    let rows = json!([[2, 5, 0, 20], [5, 5, 7, 4], [5, 5, 8, 4], [6, 5, 8, 0]]);
    let args = json!([
        64,
        113,
        hex::encode(rev),
        rows,
        7,
        [[9, -1, 3, 11], [7, 0, 1, 20]],
        0
    ]);
    let prep = Agent::open(None).unwrap().prepare_commit(&args).unwrap();
    let meta = prep.header();
    assert_eq!(meta[2], json!([4, 28, 53, 4, 93]));
    assert!(meta[3].is_null());
    let tag = revision(meta[1][3].as_str().unwrap()).unwrap();
    let frame = prep.release(&tag, 93).unwrap();
    (rev, tag, frame)
}

#[test]
fn complete_read_and_write_set_is_checked_before_open() {
    let (pin, tag, frame) = transaction();
    let dir = Scratch::new();
    let path = dir.0.join("market.deals");
    let mut out = Vec::new();
    let mut submit = |words: [u64; 10], t: Revision, input: &[u8]| {
        let scope = Scope::parse("3", &words.map(|v| v.to_string())).unwrap();
        Host::commit_phases(&dir.0, scope, pin, t, input, &mut out)
    };
    for (index, cap) in [
        (0, 509),
        (0, 447),
        (2, 4),
        (3, 8),
        (4, 8),
        (7, 27),
        (8, 19),
        (9, 3),
    ] {
        let mut words = grant().words();
        words[index] = cap;
        assert_eq!(submit(words, tag, &frame).unwrap_err().0, 18);
    }
    for n in 0..frame.len() {
        assert!(submit(grant().words(), tag, &frame[..n]).is_err());
    }
    for i in 0..frame.len() {
        let mut bad = frame.clone();
        bad[i] ^= 1;
        assert!(submit(grant().words(), tag, &bad).is_err());
    }
    let mut bad = frame.clone();
    bad.push(0);
    assert_eq!(submit(grant().words(), tag, &bad), Err((25, 0)));
    let mut bad = frame.clone();
    bad[9] ^= 1;
    assert_eq!(
        submit(grant().words(), post::seal(113, &pin, &bad), &bad),
        Err((19, 0))
    );
    assert_eq!(
        submit(grant().words(), post::seal(104, &pin, &frame), &frame),
        Err((31, 0))
    );
    assert!(!path.exists() && out.is_empty());
}

#[test]
fn result_is_for_committed_revision_and_respects_actor_minimum() {
    let dir = Scratch::new();
    let (pin, tag, frame) = transaction();
    let mut words = grant().words();
    words[1] = 5;
    words[2] = 5;
    words[3] = 7;
    words[4] = 9;
    let scope = Scope::parse("3", &words.map(|v| v.to_string())).unwrap();
    let mut out = vec![];
    Host::commit_phases(&dir.0, scope, pin, tag, &frame[..], &mut out).unwrap();
    let replies: Vec<Value> = serde_json::Deserializer::from_slice(&out)
        .into_iter()
        .map(Result::unwrap)
        .collect();
    assert_eq!(replies.len(), 4);
    assert_eq!(replies[0], json!({"added":4}));
    assert_eq!(
        replies[1],
        json!({"day":0,"counts":{"missing":11,"cancelled":11,"offered":31}})
    );
    assert_eq!(
        replies[2]["codes"],
        format!("{}{}{}", "A".repeat(11), "B".repeat(11), "C".repeat(31))
    );
    assert_eq!(
        replies[3],
        json!({"day":0,"legend":{"A":null,"B":"cancelled","C":"offered"},"codes":"ABC","ends":[11,22,53]})
    );
    assert_eq!(fs::read(dir.0.join("market.deals")).unwrap(), LEDGER);
}

#[test]
fn changed_head_cannot_move_the_answers_to_another_revision() {
    let dir = Scratch::new();
    let (pin, tag, frame) = transaction();
    let mut buf = Vec::new();
    let mut pending = fused::Pending::start_phase(&frame[..], &mut buf, &pin, &tag).unwrap();
    let writes = statements(&mut pending, &grant()).unwrap();
    let plan = pending.verify_phase().unwrap();
    grant().permit_phases(plan.bounds()).unwrap();
    let mut host = Host::open(&dir.0, grant()).unwrap();
    let (head, mut store) = host.commit_matched(true, pin, writes).unwrap();
    let mut later = Host::open(&dir.0, grant()).unwrap();
    later
        .matched_add(
            true,
            revision(&head).unwrap(),
            &b"cancel c7 a5\n"[..],
            Vec::new(),
        )
        .unwrap();
    let rows = plan
        .projected(&store.retained(&head).unwrap().unwrap().book)
        .unwrap();
    let first: Value = serde_json::from_slice(rows.split(|b| *b == 10).next().unwrap()).unwrap();
    assert_eq!(first["counts"]["offered"], 31);
    assert!(
        fs::read(dir.0.join("market.deals"))
            .unwrap()
            .ends_with(b"cancel c7 a5\n")
    );
}

#[test]
fn single_winner_and_uncertain_delivery() {
    let (pin, tag, frame) = transaction();
    for cap in [0, 12, 15, 100, usize::MAX] {
        let dir = Scratch::new();
        let submit =
            |w: &mut dyn Write| Host::commit_phases(&dir.0, grant(), pin, tag, &frame[..], w);
        assert!(matches!(
            submit(&mut Interrupt {
                limit: cap,
                written: 0
            }),
            Err((21, _))
        ));
        let mut out = vec![];
        assert_eq!(submit(&mut out), Err((19, 0)));
        assert!(out.is_empty());
        assert_eq!(fs::read(dir.0.join("market.deals")).unwrap(), LEDGER);
    }
    let dir = Scratch::new();
    fs::write(dir.0.join("market.deals"), b"").unwrap();
    let barrier = std::sync::Barrier::new(2);
    let attempt = || {
        let mut out = vec![];
        barrier.wait();
        let result = Host::commit_phases(&dir.0, grant(), pin, tag, &frame[..], &mut out);
        assert_eq!(out.is_empty(), result.is_err());
        result
    };
    let mut results = std::thread::scope(|scope| {
        let t = scope.spawn(attempt);
        [attempt(), t.join().unwrap()]
    });
    results.sort();
    assert_eq!(results, [Ok(()), Err((19, 0))]);
    assert_eq!(fs::read(dir.0.join("market.deals")).unwrap(), LEDGER);
}
