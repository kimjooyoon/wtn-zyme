use super::*;
use serde_json::Value;
use wtn_zyme::book::fused::history::sequence::Sequence;

fn digest(bytes: &[u8]) -> String {
    hex::encode(Sha256::digest(bytes))
}

fn run(args: &[String], input: &[u8]) -> R<Vec<u8>> {
    let mut out = vec![];
    let answer = Host::forecast_chain(&args[0], &args[1..], input, &mut out);
    assert!(answer == Ok(true) || out.is_empty());
    answer.map(|_| out)
}

fn quote(args: &[String], input: &[u8]) -> R<Value> {
    Sequence::read(&args[0], &args[1], &args[3], input)?.quote()
}

fn grants(log: &[u8], key: &Value, frame: &[u8], n: usize, cap: usize) -> (Vec<String>, Vec<u8>) {
    let input = [log, frame].concat();
    let mut args = vec![
        n.to_string(),
        key.as_str().unwrap().to_owned(),
        digest(log),
        log.len().to_string(),
        cap.to_string(),
    ];
    let q = quote(&args, &input).unwrap();
    assert_eq!(q[4], args[2]);
    assert_eq!(q[12], n * 135);
    assert_eq!(q[13], false);
    assert!(q.to_string().len() < 256);
    args.extend(q.as_array().unwrap()[6..12].iter().map(Value::to_string));
    (args, input)
}

#[test]
fn five_wire_formats_share_the_same_prefix_and_match_separate_predictions() {
    let mut agent = Agent::open(None).unwrap();
    let src = json!([2, [[0, 1, [112]], [1, 0], [5, 1, [0, 1]], [5, 17, []]]]);
    let key = agent.request(&json!([45, src])).unwrap();
    let mut ledger = b"deposit p 100\noffer c7 p 30\n".to_vec();
    let mut records = vec![];
    let mut steps = vec![];
    let mut cap = 0;
    for op in [114, 128, 131, 136, 142, 142, 131, 114] {
        let spec = match op {
            114 => json!(7),
            128 | 131 => json!([[1, 4, 1, 5], [2, 3], [1, 4]]),
            136 => json!([[1, 2, 5, 3], [[1, 3], [3, 1, 2], [1, 3]]]),
            _ => json!("phase_counts c7 c3 c3 c1\nphases c7 c3 c3 c1\nphase_runs c7 c3 c3 c1\n"),
        };
        let mutation = b"deposit p 30\nday\n";
        let mut req = json!([64, op, digest(&ledger), key[1], src, [30], spec, 0]);
        if op == 114 {
            req.as_array_mut().unwrap().insert(7, json!([[1, 2, 5, 1]]));
        }
        let prepare = agent
            .request(&json!([
                64,
                129,
                ledger.len(),
                digest(mutation),
                req,
                262144
            ]))
            .unwrap();
        let effects = agent
            .request(&json!([64, 147, req, digest(mutation), null]))
            .unwrap();
        let draft = agent.prepare_commit(&req).unwrap();
        let tag = draft.header()[1][3].as_str().unwrap().to_owned();
        let frame = draft.release(&revision(&tag).unwrap(), 262144).unwrap();
        let mut words = vec![digest(&ledger), tag, digest(mutation)];
        words.extend(effects[3].as_array().unwrap().iter().map(Value::to_string));
        let record = reconcile::record(&ledger, &words, &frame);
        cap += u32::from_le_bytes(record[99..103].try_into().unwrap()) as usize;
        records.extend(record);
        steps.push(prepare);
        ledger.extend_from_slice(mutation);
    }
    let ticket = agent.request(&json!([64, 146, steps, 262144])).unwrap();
    let plan = &ticket[2];
    let frame = hex::decode(plan[4].as_str().unwrap()).unwrap();
    let (args, input) = grants(&ledger, &plan[2], &frame, steps.len(), cap);
    assert_eq!(run(&args, &input).unwrap(), records);
    order::mixed(&args, &input, &records, &ledger);
    let dir = Scratch::new();
    fs::write(dir.0.join("market.deals"), &ledger).unwrap();
    let (mut read, _) = resume::recover(plan, &ledger, cap);
    read[4] = "15".into();
    let mut check = vec![args[0].clone(), digest(&records)];
    check.extend(read);
    let mut out = vec![];
    Host::reconcile(
        &dir.0,
        &check,
        records.as_slice().chain(frame.as_slice()),
        &mut out,
    )
    .unwrap();
    assert_eq!(serde_json::from_slice::<Value>(&out).unwrap()[2], true);
    replies::mixed(&dir.0, &check[2..], &records, &frame, cap);
    assert_eq!(fs::read(dir.0.join("market.deals")).unwrap(), ledger);
    for (i, value) in [
        (0, "1"),
        (1, &"00".repeat(32)),
        (2, &"01".repeat(32)),
        (3, "99"),
        (4, &(cap - 1).to_string()),
        (5, "2"),
        (6, "15"),
        (7, "11"),
        (8, "2"),
        (9, "8"),
        (10, "1"),
    ] {
        let mut bad = args.clone();
        bad[i] = value.to_string();
        assert!(run(&bad, &input).is_err(), "word {i}");
    }
    for i in [0, 1, 4, 7, 8, 10] {
        let mut bad = args.clone();
        bad[i].insert(0, '0');
        assert!(run(&bad, &input).is_err(), "canonical {i}");
    }
    for end in 0..input.len() {
        assert!(quote(&args, &input[..end]).is_err(), "{end}");
    }
    for i in [0, ledger.len() - 2, ledger.len(), input.len() - 1] {
        let mut bad = input.clone();
        bad[i] ^= 1;
        assert!(quote(&args, &bad).is_err());
        assert!(run(&args, &bad).is_err());
    }
    assert!(run(&args, &[input.as_slice(), b"\n"].concat()).is_err());
}

pub(super) fn pack(ledger: &[u8], tickets: Vec<Value>) -> (Vec<String>, Vec<u8>) {
    let mut agent = Agent::open(None).unwrap();
    let ticket = agent.request(&json!([64, 117, tickets])).unwrap();
    let plan = agent
        .request(&json!([64, 120, ticket, [7, [[7, 1, 2, 1]]], 65536]))
        .unwrap();
    let frame = hex::decode(plan[4].as_str().unwrap()).unwrap();
    let args = vec![
        tickets.len().to_string(),
        ticket[2].as_str().unwrap().to_string(),
        digest(ledger),
        ledger.len().to_string(),
    ];
    (args, [ledger, &frame[..]].concat())
}

#[test]
fn new_prediction_refuses_intervening_lines_and_post_approval_suffix() {
    let first = recovery::build(b"", 11).2;
    let mut state = b"deposit p 11\nday\n".to_vec();
    for gap in [false, true] {
        let mut log = state.clone();
        if gap {
            log.extend(b"day\n");
        }
        let next = recovery::build(&log, 12).2;
        log.extend(b"deposit p 12\nday\n");
        let (args, input) = pack(&log, vec![first.clone(), next]);
        assert_eq!(quote(&args, &input).is_err(), gap);
    }
    state.extend(b"day\n");
    let (args, input) = pack(&state, vec![first]);
    assert!(quote(&args, &input).is_err());
}

#[test]
fn late_refusal_does_not_release_a_valid_earlier_record() {
    let first = recovery::build(b"", 11).2;
    let seed = b"deposit p 11\nday\n";
    let invalid = b"cancel missing p\n";
    let (row, _) = seeded(seed, invalid);
    let plan = json!([
        117,
        1,
        [[seed.len(), invalid.len(), row[0], row[1], row[2]]]
    ]);
    let key = digest(
        &[
            b"zyme.event.observation.1\0".as_slice(),
            plan.to_string().as_bytes(),
        ]
        .concat(),
    );
    let log = [seed.as_slice(), invalid].concat();
    let (mut args, input) = pack(&log, vec![first, json!([64, 117, key, plan, false])]);
    let estimate = quote(&args, &input).unwrap();
    args.push("8192".into());
    args.extend(
        estimate.as_array().unwrap()[6..12]
            .iter()
            .map(Value::to_string),
    );
    assert_eq!(run(&args, &input), Err((26, 1)));
    order::invalid(&args, &input);
}
