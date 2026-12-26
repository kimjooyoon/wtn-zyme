use super::{Agent, Flow, Input, Value, execute, fixtures, from_value, json, witness::Witness};

struct Packet {
    flows: [Flow; 2],
    ids: Vec<u8>,
    arity: u64,
}

fn packet(agent: &mut Agent, key: usize, spec: &Value, witness: &mut Option<Witness>) -> Packet {
    let width = spec[1].as_u64().unwrap();
    let seed_len = spec[2].as_array().unwrap().len();
    let mask = spec[3].as_u64().unwrap();
    let view = spec[4].as_u64().unwrap();
    let credit = view % 2 == 1 && matches!(mask, 4 | 8 | 12);
    let ids: Vec<u8> = (0..8).filter(|&i| i != 4 || credit).collect();
    let package = agent.request(&json!([39, spec])).unwrap();
    assert_eq!(package.as_array().unwrap().len(), 4);
    let (pin, pack, graph) = (&package[1], &package[2], &package[3]);
    assert_eq!(package[0], 39);
    assert_eq!(graph[1], json!([width, seed_len, mask, view]));
    assert_eq!(graph[3], json!(ids));
    let job = agent.request(&json!([19, spec[5]])).unwrap();
    let src = &job[1];
    let arity = job[2].as_u64().unwrap();
    assert_eq!(job, json!([19, pack[6][3], arity, [], 0, []]));
    if width == 64 {
        assert_eq!(arity, if view == 0 { 139 } else { 136 });
    }
    let frame = agent.request(&json!([12, src])).unwrap();
    let artifact = &frame[1];
    let dag = &graph[2];
    assert_eq!(
        frame,
        json!([12, [artifact[0], [], artifact[2], artifact[3], [], dag]])
    );
    assert_eq!(agent.request(&json!([4, src])).unwrap(), json!([4, dag]));
    assert_eq!(&dag.as_array().unwrap()[..2], &[1, 0]);
    if let Some(w) = witness {
        w.packet(key, spec, &job, artifact);
    }
    let flows = [
        Flow::compile(spec).unwrap(),
        Flow::restore(pin, pack).unwrap(),
    ];
    assert_eq!(Flow::restore(&Value::Null, pack).err(), Some((31, 0)));
    for flow in &flows {
        assert_eq!(flow.strategies(), ids);
        assert_eq!(flow.select(), if credit { 4 } else { 2 });
    }
    Packet { flows, ids, arity }
}

#[derive(Default)]
struct Counts {
    cases: usize,
    variants: usize,
    max_arity: u64,
    faults: usize,
    rejected: usize,
    decisive: usize,
    shorter: usize,
    stable: usize,
    first: usize,
    empty: usize,
}

fn check_prefix(
    flow: &Flow,
    id: u8,
    rows: &[Input],
    ceiling: usize,
    expected: &Value,
    counts: &mut Counts,
) {
    let pulled: usize = from_value(expected[1][0].clone()).unwrap();
    if rows.is_empty() {
        assert_eq!(*expected, json!([0, [0, [], [0, 4, 0]]]));
        let extended = execute(flow, id, &[Ok(vec![1, 10])], ceiling);
        assert_eq!(extended[1][0], 1);
        assert_eq!(extended[1][2][0], 1);
        counts.empty += 1;
        return;
    }
    if expected[1][2][0] == 1 {
        assert_eq!(pulled, rows.len());
        assert_eq!(expected[1][2][3], pulled);
        return;
    }
    assert!((1..=rows.len()).contains(&pulled));
    for n in 1..pulled {
        let prior = execute(flow, id, &rows[..n], ceiling);
        assert_eq!(prior[1][0], n);
        assert_eq!(prior[1][2][0], 1);
        assert_eq!(prior[1][2][3], n);
        counts.shorter += 1;
    }
    let mut prefix = rows[..pulled].to_vec();
    assert_eq!(execute(flow, id, &prefix, ceiling), *expected);
    for extra in [Err((91, 53)), Ok(vec![]), rows[0].clone()] {
        prefix.push(extra);
        assert_eq!(execute(flow, id, &prefix, ceiling), *expected);
        prefix.pop();
    }
    counts.stable += 4;
}

pub fn check(agent: &mut Agent, select: Option<usize>) -> Value {
    let target = std::env::var_os("FEEDBACK_TRACE");
    let mut witness = target.as_ref().map(|_| Witness::new());
    let specs = fixtures::instances();
    let mut c = Counts::default();
    let mut evidence = None;
    for (key, (spec, cases)) in specs.iter().enumerate() {
        let p = packet(agent, key, spec, &mut witness);
        c.max_arity = c.max_arity.max(p.arity);
        for flow in &p.flows {
            for &id in &p.ids {
                for (row, code, at) in [(Err((88, 72)), 88, 72), (Ok(vec![]), 25, 0)] {
                    let report = json!([0, [1, [], [0, code, at]]]);
                    check_prefix(flow, id, &[row], 0, &report, &mut c);
                    c.first += 1;
                }
            }
        }
        for (rows, ceiling) in cases {
            let report = execute(&p.flows[0], 0, rows, *ceiling);
            for (source, flow) in p.flows.iter().enumerate() {
                for &id in &p.ids {
                    let observed = execute(flow, id, rows, *ceiling);
                    assert_eq!(observed, report, "{}", json!([key, c.cases, source, id]));
                    check_prefix(flow, id, rows, *ceiling, &report, &mut c);
                }
            }
            if spec[4].as_u64().unwrap() >= 2 {
                assert_eq!(report[0], 0);
                assert_eq!(report[1][1], json!([]));
            }
            let verdict = &report[1][2];
            if verdict[0] == 0 {
                c.faults += 1;
                c.decisive += usize::from(!rows.is_empty());
                if verdict[1] == 92 {
                    assert_eq!(*verdict, json!([0, 92, 14]));
                    assert_ne!(report[1][0], verdict[2]);
                    c.rejected += 1;
                }
            }
            if let Some(w) = &mut witness {
                w.case(c.cases, key, spec, rows, *ceiling, &report);
            }
            if select == Some(c.cases) {
                evidence = Some(json!([c.cases, key, ceiling, report]));
            }
            c.cases += 1;
            c.variants += p.ids.len();
        }
    }
    assert_eq!(select.is_some(), evidence.is_some());
    if let (Some(path), Some(w)) = (target, witness) {
        std::fs::write(path, w.finish()).unwrap();
    }
    let mut result = json!({
        "packets":specs.len(),"cases":c.cases,"variants_checked":c.variants,
        "restored_variants":c.variants,"pin_rejections":specs.len(),"max_arity":c.max_arity,
        "faults":c.faults,"rejected_callbacks":c.rejected,"decisive":c.decisive,
        "prefix_success":c.shorter,"suffix_equal":c.stable,"first_faults":c.first,
        "empty_extensions":c.empty
    });
    if let Some(item) = evidence {
        result["evidence"] = item;
    }
    result
}
