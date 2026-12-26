fn holdout(c: &mut Channel, v: &mut Value, code: &[u8]) {
    let [write, read, save, load] = [0, 1, 2, 3].map(|i| num(&v["route"][i][0]));
    let stage = Stage::new();
    let reference = stage.dir("ref");
    let winner = stage.dir("winner");
    let matched = stage.dir("matched");
    let (rows, questions) = inputs(false);
    let body = text(&rows);
    let ack = add(&reference, &body);
    let reply = run(&mut bridge(&winner, write, true), &block(&rows, code));
    let rev = hex::decode(sha(&body)).unwrap();
    check_bytes(&reply[..32], &rev);
    let query = text(&questions);
    let snap = snapshot(&reference, &query);
    let answer = run(&mut bridge(&winner, read, false), &ids(&questions));
    check_bytes(&answer, &[rev, balance_bytes(&snap, &questions)].concat());
    check_bytes(&run(&mut bridge(&matched, save, true), &body), &ack);
    check_bytes(&run(&mut bridge(&matched, load, false), &query), &snap);
    let isolated = stage.dir("combined");
    let mode = num(&v["commit_view"]["route"][0]);
    let plan = super::joined::Plan::new(c, &rows, &questions);
    let result = run(&mut plan.host(&isolated, mode), &plan.bytes);
    v["commit_view"]["plans"][1] = plan.reads.clone();
    v["commit_view"]["writes"][1] = plan.writes.clone();
    v["commit_view"]["holdout"] = json!([mode, plan.receipt(&result, &ack, &snap)]);
    let dedicated = stage.dir("view");
    let program = stage.dir("program");
    let output = run(&mut plan.view(&dedicated), &plan.bytes);
    v["view_bin"][1] = plan.receipt(&output, &ack, &snap);
    let output = run(&mut plan.program.host(&program), &plan.program.bytes);
    let prior = stage.dir("prior");
    check_bytes(
        &run(&mut plan.program.prior(&prior), &plan.program.bytes),
        &output,
    );
    v["program"][1] = json!([plan.program.witness(), plan.receipt(&output, &ack, &snap)]);
    for path in [
        &winner, &matched, &reference, &isolated, &dedicated, &program, &prior,
    ] {
        check_bytes(&history(path), &body);
    }
    v["holdout"] = json!([rows.len(), questions.len(), sha(&body), sha(&answer)]);
    v["matched"][1] = digest(&[&body, &ack, &query, &snap]);
}
struct Job<'a>(&'static str, Command, &'a [u8]);
type Output = BTreeMap<&'static str, Vec<u8>>;
fn trial(
    stage: &Stage,
    packets: &[Vec<u8>],
    queries: &[Vec<u8>],
    i: usize,
    samples: &mut Samples,
    data: &[u8],
    plan: &super::joined::Plan,
) -> Output {
    let [db, raw, compiled, binary, project, tape, base, index]: [PathBuf; 8] = [
        "wtn", "raw", "kernel", "binary", "project", "tape", "base", "index",
    ]
    .map(|n| stage.dir(n));
    let retained = stage.dir("joined");
    let compact = stage.dir("joined_index");
    let dedicated = stage.dir("view");
    let program = stage.dir("program");
    let prior = stage.dir("prior");
    let folders = [
        &db, &raw, &compiled, &binary, &project, &tape, &base, &index, &retained, &compact,
        &dedicated, &program, &prior,
    ];
    let mut jobs = vec![
        Job("wtn.add", wtn(&db, "add"), data),
        Job("bridge.3", bridge(&raw, 3, true), &packets[0]),
        Job("bridge.3.kernel", bridge(&compiled, 3, true), &packets[1]),
        Job("bridge.4", bridge(&binary, 4, true), &packets[2]),
        Job("bridge.6", bridge(&project, 6, true), &packets[2]),
        Job(
            "zyme.38",
            {
                let mut cmd = zyme();
                cmd.arg("0");
                cmd
            },
            &packets[3],
        ),
        Job("zyme.69", zyme(), &packets[4]),
        Job("bridge.69.3", bridge(&tape, 69, true), &packets[5]),
        Job("bridge.70", bridge(&base, 70, true), data),
        Job("bridge.72", bridge(&index, 72, true), data),
        Job("bridge.74", plan.host(&retained, 74), &plan.bytes),
        Job("bridge.76", plan.host(&compact, 76), &plan.bytes),
        Job("view.76", plan.view(&dedicated), &plan.bytes),
        Job(
            "program.78",
            plan.program.host(&program),
            &plan.program.bytes,
        ),
        Job("prior.78", plan.program.prior(&prior), &plan.program.bytes),
    ];
    let mut reads = [
        Job("wtn.snapshot", wtn(&db, "snapshot"), &queries[0]),
        Job("bridge.71", bridge(&base, 71, false), &queries[0]),
        Job("bridge.73", bridge(&index, 73, false), &queries[0]),
        Job("bridge.0", bridge(&raw, 0, false), &queries[1]),
        Job("bridge.5", bridge(&binary, 5, false), &queries[2]),
        Job("bridge.7", bridge(&project, 7, false), &queries[2]),
        Job("bridge.69.0", bridge(&tape, 69, false), &queries[3]),
    ];
    if i % 2 == 1 {
        reads.reverse();
    }
    let width = jobs.len();
    jobs.rotate_left(i * 5 % width);
    super::joined::program::alternate(&mut jobs, i, |job| match job.0 {
        "prior.78" => 1,
        "program.78" => 78,
        _ => 0,
    });
    reads.rotate_left(i * 3 % 7);
    jobs.extend(reads);
    let mut output = Output::new();
    for rss in [false, true] {
        for Job(name, cmd, input) in &mut jobs {
            let reply = samples.measure(name, cmd, input, rss);
            if rss {
                check_bytes(&reply, &output[name]);
            } else {
                assert!(output.insert(*name, reply).is_none());
            }
        }
        for p in folders {
            check_bytes(&history(p), data);
            if !rss {
                fs::remove_file(p.join("market.deals")).unwrap();
            }
        }
    }
    output
}
