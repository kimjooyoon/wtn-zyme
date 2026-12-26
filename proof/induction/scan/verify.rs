use super::{
    Agent, Fault, Flow, Value, execute, execute_stream,
    fixtures::{self, CALLBACK, Case, LIMIT, PAIRS, SHORT},
    json,
    stream::{Packet, Witness, packet},
};

#[derive(Default)]
struct Counts {
    short: usize,
    faults: usize,
    partial: usize,
    first: usize,
    rejected: usize,
    eof: usize,
    prior: usize,
    stable: usize,
    pairs: usize,
    hidden: usize,
    variants: usize,
    restored: usize,
    boundaries: usize,
}

fn reject(stop: Option<usize>) -> Option<(usize, Fault)> {
    stop.map(|index| (index, CALLBACK))
}

fn validate(mask: u64, view: u64, case: &Case, report: &Value, c: &mut Counts) -> u8 {
    let (rows, stop) = case;
    let pulled = report[0].as_u64().unwrap() as usize;
    let attempts = report[1].as_array().unwrap();
    let status = &report[2];
    c.short += 1;
    for (i, a) in attempts.iter().enumerate() {
        assert!(view < 2);
        assert_eq!(a[0], i);
        assert_eq!(a[1], json!(rows[i].as_ref().unwrap()));
        assert_eq!(
            a[2].as_array().unwrap().len(),
            if view == 0 { 11 } else { 8 }
        );
    }
    if status[0] == 1 {
        assert_eq!(pulled, rows.len());
        assert!(pulled > 0);
        assert_eq!(attempts.len(), if view < 2 { pulled } else { 0 });
        assert_eq!(*status, json!([1, [], status[2], pulled, pulled]));
        if view < 2 {
            assert_eq!(status[2], attempts.last().unwrap()[2]);
        }
        return 0;
    }
    c.faults += 1;
    c.partial += usize::from(!attempts.is_empty());
    if rows.is_empty() {
        assert_eq!(*report, json!([0, [], [0, 4, 0]]));
        c.eof += 1;
        return 1;
    }
    assert!((1..=rows.len()).contains(&pulled));
    let idx = pulled - 1;
    let input = match &rows[idx] {
        Err(f) => Some(*f),
        Ok(row) if row.len() != 4 => Some((25, idx)),
        Ok(row) if row[0] > 7 || mask & (1 << row[0]) == 0 => Some((26, idx)),
        _ => None,
    };
    if let Some((code, at)) = input {
        assert_eq!(*status, json!([0, code, at]));
        assert_eq!(attempts.len(), if view < 2 { idx } else { 0 });
        c.first += 1;
        2
    } else {
        assert!(view < 2);
        assert_eq!(*stop, Some(idx));
        assert_eq!(*status, json!([0, CALLBACK.0, CALLBACK.1]));
        assert_eq!(attempts.len(), pulled);
        c.rejected += 1;
        3
    }
}

fn replay(flow: &Flow, id: u8, case: &Case, expected: &Value, earlier: &[Value], c: &mut Counts) {
    let (rows, stop) = case;
    let pulls = expected[0].as_u64().unwrap() as usize;
    let sink = reject(*stop);
    for (i, prior) in earlier.iter().enumerate() {
        let n = i + 1;
        let seen = execute(flow, id, &rows[..n], sink);
        assert_eq!(&seen, prior);
        assert_eq!(seen[0], n);
        assert_eq!(seen[2], json!([1, [], seen[2][2], n, n]));
        let count = expected[1].as_array().unwrap().len().min(n);
        assert_eq!(
            seen[1].as_array().unwrap(),
            &expected[1].as_array().unwrap()[..count]
        );
        if count > 0 {
            assert_eq!(seen[2][2], expected[1][n - 1][2]);
        }
        c.prior += 1;
    }
    let mut prefix = rows[..pulls].to_vec();
    assert_eq!(execute(flow, id, &prefix, sink), *expected);
    for next in [Err((88, 72)), Ok(vec![]), Ok(vec![2, 1, 0, 10])] {
        prefix.push(next);
        assert_eq!(execute(flow, id, &prefix, sink), *expected);
        prefix.pop();
    }
    c.stable += 4;
}

struct Run {
    counts: Counts,
    witness: Option<Witness>,
    index: Option<usize>,
    evidence: Option<Value>,
}

impl Run {
    fn short(&mut self, key: usize, n: usize, spec: &Value, p: &Packet, case: &Case) -> Value {
        let mask = spec[3].as_u64().unwrap();
        let view = spec[4].as_u64().unwrap();
        let (rows, stop) = case;
        let sink = reject(*stop);
        let expected = execute(&p.flows[0], 0, rows, sink);
        let origin = validate(mask, view, case, &expected, &mut self.counts);
        let earlier: Vec<_> = if origin >= 2 {
            (1..expected[0].as_u64().unwrap() as usize)
                .map(|n| execute(&p.flows[0], 0, &rows[..n], sink))
                .collect()
        } else {
            vec![]
        };
        for (path, flow) in p.flows.iter().enumerate() {
            for &id in &p.ids {
                let report = execute(flow, id, rows, sink);
                assert_eq!(report, expected, "{}", json!([n, key, path, id]));
                if origin >= 2 {
                    replay(flow, id, case, &expected, &earlier, &mut self.counts);
                }
                self.tally(path);
            }
        }
        if let Some(w) = &mut self.witness {
            w.sample(key, n, spec, case, &expected);
        }
        if self.index == Some(n) {
            self.evidence = Some(json!([n, key, origin, stop, expected]));
        }
        expected
    }

    fn tally(&mut self, path: usize) {
        if path == 0 {
            self.counts.variants += 1;
        } else {
            self.counts.restored += 1;
        }
    }

    fn collision(&mut self, key: usize, n: usize, spec: &Value, p: &Packet) {
        let [input, callback] = fixtures::collision(spec[3].as_u64().unwrap());
        let a = self.short(key, n, spec, p, &input);
        let b = self.short(key, n + 1, spec, p, &callback);
        assert_eq!(a[0], 2);
        assert_eq!(b[0], 2);
        assert_eq!(a[2], json!([0, CALLBACK.0, CALLBACK.1]));
        if spec[4].as_u64().unwrap() < 2 {
            assert_eq!(a[2], b[2]);
            assert_eq!(a[1], json!([b[1][0]]));
            assert_eq!(b[1].as_array().unwrap().len(), 2);
            assert_eq!(b[1][1][2][0], 0);
            self.counts.pairs += 1;
        } else {
            assert_eq!(b[2][0], 1);
            assert_eq!(b[2][2][0], 0);
            self.counts.hidden += 1;
        }
    }

    fn boundary(&mut self, key: usize, n: usize, spec: &Value, p: &Packet) {
        let row = fixtures::bound(spec[3].as_u64().unwrap());
        let total = row[3].checked_mul(LIMIT as u64).unwrap();
        let last = if spec[4] == 2 {
            json!([1, 0, total, 0, 0, 0, 0, 0, 0, 0, 0])
        } else {
            json!([1, total, total, 0, 0, 0, 0, 1])
        };
        let full = json!([LIMIT, [], [1, [], last, LIMIT, LIMIT]]);
        let cap = json!([LIMIT + 1, [], [0, 4, LIMIT]]);
        for (j, expected) in [&full, &cap].into_iter().enumerate() {
            for (path, flow) in p.flows.iter().enumerate() {
                for &id in &p.ids {
                    let repeated = std::iter::repeat_n(Ok(&row[..]), LIMIT);
                    let overflow = (j == 1).then_some(Err((88, 72)));
                    let got = execute_stream(flow, id, repeated.chain(overflow), reject(Some(0)));
                    assert_eq!(&got, expected, "{}", json!([key, j, path, id]));
                    self.tally(path);
                }
            }
            self.counts.boundaries += 1;
            if self.index == Some(n + j) {
                self.evidence = Some(json!([n + j, key, j * 2, 0, expected]));
            }
        }
        self.witness
            .as_mut()
            .unwrap()
            .boundary(key, spec, &full, &cap);
    }
}

pub fn check(agent: &mut Agent, index: Option<usize>) -> Value {
    let target = std::env::var_os("SCAN_TRACE");
    let mut run = Run {
        counts: Counts::default(),
        witness: target.as_ref().map(|_| Witness::new(true)),
        index,
        evidence: None,
    };
    let packets = fixtures::packets();
    let mut boundary = packets.len() * (SHORT + PAIRS);
    for (key, spec) in packets.iter().enumerate() {
        let p = packet(agent, key, spec, &mut run.witness);
        assert_eq!(p.arity, 4);
        let mask = spec[3].as_u64().unwrap();
        for (i, case) in fixtures::cases(mask).iter().enumerate() {
            run.short(key, key * SHORT + i, spec, &p, case);
        }
        run.collision(key, packets.len() * SHORT + key * PAIRS, spec, &p);
        if target.is_some() && spec[4].as_u64().unwrap() >= 2 {
            run.boundary(key, boundary, spec, &p);
            boundary += 2;
        }
    }
    assert_eq!(index.is_some(), run.evidence.is_some());
    if let (Some(path), Some(w)) = (target, run.witness) {
        std::fs::write(path, w.finish()).unwrap();
    }
    let c = run.counts;
    assert_eq!(c.variants, c.restored);
    assert_eq!(c.faults, c.eof + c.rejected + c.first);
    let mut report = json!({
        "packets":packets.len(),"pin_rejections":packets.len(),
        "short_cases":c.short,"short_faults":c.faults,"faults_after_callback":c.partial,
        "empty":c.eof,"input_faults":c.first,"callback_faults":c.rejected,
        "visible_pairs":c.pairs,"hidden_pairs":c.hidden,
        "prefix_success":c.prior,"suffix_equal":c.stable,
        "variants_checked":c.variants,"restored_variants":c.restored,"boundary_cases":c.boundaries
    });
    if let Some(row) = run.evidence {
        report["evidence"] = row;
    }
    report
}
