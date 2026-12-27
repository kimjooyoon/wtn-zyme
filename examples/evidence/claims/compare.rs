use super::*;
pub(super) fn compare(c: &mut Channel, n: usize, binary: &Value) -> Value {
    let initial = seed(n);
    let p = Plan::new(c, &initial, n, 40);
    measure(c, &initial, &p, binary, Flow::Prepared)
}

pub(super) enum Flow {
    Prepared,
    Separate(Value),
    Direct,
    Market(Vec<u8>),
    Session(Vec<u8>, Vec<u8>),
}

pub(super) fn measure(
    c: &mut Channel,
    initial: &[u8],
    p: &Plan,
    binary: &Value,
    flow: Flow,
) -> Value {
    let n = p.grant[9] as usize;
    let questions = p.questions;
    let stage = Stage::new();
    let reference = stage.dir("oracle");
    install(&reference, initial);
    let expected = [add(&reference, &p.writes), snapshot(&reference, questions)].concat();
    let after = history(&reference);
    check_bytes(&after, &[initial, &p.writes].concat());
    let values = lines(&expected);
    if p.mode == 80 {
        assert_eq!(values.len(), 4);
        assert_eq!(values[1]["has"], 5);
        assert_eq!(values[1]["held"][0]["bond"], 40);
        assert_eq!(values[2]["has"], 0);
    } else if p.mode == 92 {
        assert_eq!(values.len(), 2);
        assert_eq!(values[1]["has"], market::remaining(p));
    } else {
        assert_eq!(values.len(), 2);
        assert_eq!(values[1]["has"], 0);
    }
    let trial = |side: usize, rss: bool| {
        let scratch = Stage::new();
        let root = scratch.dir("trial");
        install(&root, initial);
        let (out, t, stages) = if let Flow::Session(search, ack) = &flow {
            if side == 0 {
                market::pipeline(&root, p, search, 0, rss)
            } else {
                session::pipeline(&root, p, ack, rss)
            }
        } else if let Flow::Market(search) = &flow {
            market::pipeline(&root, p, search, side, rss)
        } else if side == 0 {
            let (a, x) = observe(&mut wtn(&root, "add"), &p.writes, rss);
            let (b, y) = observe(&mut wtn(&root, "snapshot"), questions, rss);
            ([a, b].concat(), if rss { x.max(y) } else { x + y }, None)
        } else if !matches!(flow, Flow::Prepared) {
            selection::pipeline(&root, p, rss, matches!(flow, Flow::Direct))
        } else {
            let (data, t) = observe(&mut p.submit(&root), &p.frame, rss);
            (data, t, None)
        };
        let bytes = history(&root);
        check_bytes(&after, &bytes);
        check_bytes(&expected, &out);
        (bytes, out, t, stages)
    };
    let results = [0, 1].map(|i| {
        let (ledger, reply, ..) = trial(i, false);
        digest(&[&ledger, &reply])
    });
    let mut windows = Vec::new();
    let mut baseline = [Vec::new(), Vec::new()];
    let mut phases = [Vec::new(), Vec::new()];
    for (pass, parts) in phases.iter_mut().enumerate() {
        let mut samples = [[vec![], vec![]], [vec![], vec![]]];
        for k in 0..25 {
            let rss = k >= 20;
            let first = (pass + k) % 2;
            for side in [first, 1 - first] {
                let (_, _, t, stages) = trial(side, rss);
                if side == 0 {
                    baseline[pass].extend(stages);
                } else {
                    parts.extend(stages);
                }
                samples[side][usize::from(rss)].push(t);
            }
        }
        windows.push(samples);
    }
    let mut scope = json!([
        p.request,
        p.grant,
        p.tag,
        binary,
        digest(&[initial])[0],
        results
    ]);
    let mut lhs = p.writes.len() + questions.len();
    let mut stdin = p.frame.len();
    match &flow {
        Flow::Prepared => (),
        Flow::Session(search, ack) => {
            lhs += search.len();
            stdin = ack.len();
            scope
                .as_array_mut()
                .unwrap()
                .push(json!([96, baseline, phases, session::CEILING]));
        }
        Flow::Market(search) => {
            lhs += search.len();
            stdin += serde_json::to_vec(&p.request[2]).unwrap().len();
            scope
                .as_array_mut()
                .unwrap()
                .push(json!([90, baseline, phases]));
        }
        Flow::Separate(compiler) => {
            stdin += p.frame.len() + line(&p.request).len();
            scope
                .as_array_mut()
                .unwrap()
                .push(json!([84, compiler, phases]));
        }
        Flow::Direct => {
            stdin += serde_json::to_vec(&p.request[2]).unwrap().len();
            scope.as_array_mut().unwrap().push(json!([88, phases]));
        }
    }
    let decision = json!([67, 4, scope, windows]);
    let result = c.call(&decision);
    assert_eq!(result[0], 67);
    let pick = result[2].as_u64().unwrap() as usize;
    let (ledger, out, ..) = trial(pick, false);
    json!({"writes":n,"wire":[lhs,stdin],"decision":[decision,result],
        "applied":[pick,digest(&[&ledger,&out])]})
}

pub(super) fn preference(
    c: &mut Channel,
    rows: &[Value],
    initial: &[u8],
    p: &Plan,
    search: &[u8],
    ack: &[u8],
) -> Value {
    let pair = json!([rows[5]["decision"], rows[6]["decision"]]);
    assert_eq!(rows[5]["applied"][1], rows[6]["applied"][1]);
    let mut results = Vec::new();
    for mask in 0..=3 {
        let decision = c.call(&json!([67, 5, mask, pair]));
        assert_eq!(decision[7], false);
        let stage = Stage::new();
        let dir = stage.dir("preferred");
        install(&dir, initial);
        let (output, ..) = match decision[2].as_u64().unwrap() {
            0 => market::pipeline(&dir, p, search, 0, false),
            717 if mask & 1 != 0 => market::pipeline(&dir, p, search, 1, false),
            727 if mask & 2 != 0 => session::pipeline(&dir, p, ack, false),
            _ => panic!("{decision}"),
        };
        let after = history(&dir);
        let proof = digest(&[&after, &output]);
        assert_eq!(proof, rows[5]["applied"][1]);
        results.push(json!([decision, proof]));
    }
    json!(results)
}
