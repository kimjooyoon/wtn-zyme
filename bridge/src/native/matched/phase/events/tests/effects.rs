use super::*;
use serde_json::Value;

const STATE: &[u8] = b"deposit p 200\noffer c7 p 50\noffer c3 p 20\ncancel c3 p\n";
const WRITE: &[u8] = b"deposit p 30\nday\n";

fn submit(root: &Path, row: &Value, frame: &[u8]) -> R<Vec<u8>> {
    let args: Vec<_> = row.as_array().unwrap()[1..]
        .iter()
        .map(|v| match v.as_str() {
            Some(s) => s.to_owned(),
            None => v.to_string(),
        })
        .collect();
    let mut out = Vec::new();
    let accepted = match frame[0] {
        114 => Host::commit_events(root, &args, frame, &mut out),
        128 => Host::commit_windows(root, &args, frame, &mut out),
        131 => Host::commit_window_program(root, &args, frame, &mut out),
        136 => Host::commit_matrix(root, &args, frame, &mut out),
        142 => Host::commit_snapshot(root, &args, frame, &mut out),
        _ => unreachable!(),
    };
    assert!(out.is_empty() || accepted == Ok(true));
    accepted.and_then(|ok| ok.then_some(out).ok_or((26, 0)))
}

fn inspect(agent: &mut Agent, req: &Value, approved: &str, grants: &Value) -> Value {
    agent
        .request(&json!([64, 147, req, approved, grants]))
        .unwrap()
}

fn stage(a: &mut Agent, req: &Value, grant: &Value, expected: &[u8]) -> (Value, Vec<u8>, Vec<u8>) {
    let mut original = req.clone();
    if grant[0] == 131 {
        original[1] = json!(128);
    }
    let start = STATE.len();
    let first = json!([64, 148, start, grant[3], original]);
    let query = json!([64, 147, original, grant[3], null]);
    let quote = a.request(&query).unwrap();
    let review = a
        .request(&json!([64, 147, original, grant[3], [grant]]))
        .unwrap();
    assert_eq!(review[2], grant[0]);
    let masks: Vec<_> = review[4]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r[3].clone())
        .collect();
    let plan = a
        .request(&json!([64, 129, start, grant[3], req, 262144]))
        .unwrap();
    let key = &plan[2][2];
    let read = hex::decode(plan[3][4].as_str().unwrap()).unwrap();
    let saved = hex::encode(Sha256::digest(&read));
    let selection = json!([64, 148, grant[0], masks, key, read.len(), false]);
    let ack = json!([grant[0], grant[2], expected.len(), key, saved]);
    let receive = json!([120, key, read.len()]);
    let wire = format!("{first}\n[{grant}]\n{receive}\n{ack}\n");
    let mut out = vec![];
    wtn_zyme::book::effects::stage::serve(wire.as_bytes(), &mut out).unwrap();
    let prefix = format!("{quote}\n{selection}\n");
    let body = out.strip_prefix(prefix.as_bytes()).unwrap();
    let (recipe, frame) = body.split_at(read.len());
    assert_eq!(recipe, read);
    assert_eq!(frame, expected);
    (plan, recipe.to_vec(), frame.to_vec())
}

#[test]
fn commit_effects_and_native_host_agree_on_exact_limits_and_independent_denials() {
    let mut a = Agent::open(None).unwrap();
    let src = json!([2, [[0, 1, [112]], [1, 0], [5, 1, [0, 1]], [5, 17, []]]]);
    let key = a.request(&json!([45, src])).unwrap();
    let pin = hex::encode(Sha256::digest(STATE));
    let digest = hex::encode(Sha256::digest(WRITE));
    let rows = json!([[1, 4, 1, 5], [2, 3], [1, 4]]);
    let mut prior = None;
    for (op, spec, limits) in [
        (114, json!(7), json!([7, 1, 9])),
        (128, rows.clone(), json!([1, 1, 8, 27, 2688])),
        (131, rows, json!([1, 1, 8, 27, 2688])),
        (
            136,
            json!([[1, 2, 5, 3], [[1, 3], [3, 1, 2], [1, 3]]]),
            json!([1, 1, 9, 36, 1152]),
        ),
        (
            142,
            json!("phase_counts c7 c3 c3 c1\nphases c7 c3 c3 c1\nphase_runs c7 c3 c3 c1\n"),
            json!([7, 1, 7, 12, 1160]),
        ),
        (
            142,
            json!("phase_counts c1 c2 c3 c4 c5 c6 c7 c8\n"),
            json!([1, 1, 8, 8, 384]),
        ),
    ] {
        let mut req = json!([64, op, pin, key[1], src, [30], spec, 0]);
        if op == 114 {
            req.as_array_mut().unwrap().insert(7, json!([[1, 2, 5, 1]]));
        }
        let quote = inspect(&mut a, &req, &digest, &Value::Null);
        let draft = a.prepare_commit(&req).unwrap();
        let head = draft.header();
        let tag = head[1][3].as_str().unwrap();
        let frame = draft
            .release(
                &revision(tag).unwrap(),
                head[2][4].as_u64().unwrap() as usize,
            )
            .unwrap();
        let mut row = json!([op, pin, tag, digest, 131074, 2, WRITE.len()]);
        row.as_array_mut()
            .unwrap()
            .extend_from_slice(limits.as_array().unwrap());
        assert_eq!(quote[3], json!(row.as_array().unwrap()[4..]));
        assert_eq!(quote[4][0], json!([op, tag, frame.len(), null]));
        let d = Scratch::new();
        let file = d.0.join("market.deals");
        fs::write(&file, STATE).unwrap();
        for i in 1..row.as_array().unwrap().len() {
            let mut bad = row.clone();
            bad[i] = match i {
                1..=3 => json!("00".repeat(32)),
                4 => json!(2),
                7 => json!(16),
                8 => json!(2),
                _ => json!(row[i].as_u64().unwrap() - 1),
            };
            let review = inspect(&mut a, &req, &digest, &json!([bad]));
            assert!(review[2].is_null());
            assert_eq!(review[4][0][3], 1u64 << (i - 1));
            assert!(submit(&d.0, &bad, &frame).is_err(), "{op} {i}");
            assert_eq!(fs::read(&file).unwrap(), STATE);
        }
        let review = inspect(&mut a, &req, &digest, &json!([row]));
        assert_eq!(review[2], op);
        assert_eq!(review[5], false);
        let (resume, recipe, frame) = stage(&mut a, &req, &row, &frame);
        assert_eq!(fs::read(&file).unwrap(), STATE);
        let different = b"deposit p 400\n";
        fs::write(&file, different).unwrap();
        assert_eq!(submit(&d.0, &row, &frame), Err((19, 0)));
        assert_eq!(fs::read(&file).unwrap(), different);
        fs::write(&file, STATE).unwrap();
        let out = submit(&d.0, &row, &frame).unwrap();
        assert_eq!(fs::read(&file).unwrap(), [STATE, WRITE].concat());
        let answer = out.splitn(2, |&b| b == 10).nth(1).unwrap();
        let log = [STATE, WRITE, b"day\n"].concat();
        fs::write(&file, &log).unwrap();
        let (mut args, _) = resume::recover(&resume[3], &log, answer.len());
        if op == 114 {
            args.pop();
        }
        assert_eq!(resume::read(&d.0, &args, &recipe).unwrap(), answer);
        args[0] = "00".repeat(32);
        assert!(resume::read(&d.0, &args, &recipe).is_err());
        assert_eq!(fs::read(&file).unwrap(), log);
        match op {
            128 => prior = Some((out, quote, row, req)),
            131 => {
                let (old, quote, grant, req) = prior.take().unwrap();
                assert_eq!(old, out);
                assert_eq!(quote[4][1][1], tag);
                let choice = inspect(&mut a, &req, &digest, &json!([grant, row]));
                assert_eq!(choice[2], 131);
            }
            _ => {}
        }
    }
}
