use super::super::disk::{Samples, workload};
use super::super::judge::combined;
use super::*;

pub struct Frame {
    pub bytes: Vec<u8>,
    rev: String,
    tag: String,
    full: usize,
}

impl Frame {
    pub fn new(c: &mut Channel, rev: &str, writes: &Value, reads: &Value, full: &[u8]) -> Self {
        let result = c.call(&json!([64, 78, rev, writes, reads]));
        let bytes = serde_json::to_vec(&[writes, reads]).unwrap();
        let size = (bytes.len() as u32).to_le_bytes();
        let tag = bind(78, rev, &[size.as_slice(), &bytes, full].concat());
        assert_eq!(result[0], 64);
        assert_eq!(result[1], json!([78, 3, rev, tag]));
        assert_eq!(result[2][4], full.len());
        check_bytes(result[3].as_str().unwrap().as_bytes(), &bytes);
        Self {
            bytes,
            rev: rev.into(),
            tag,
            full: full.len(),
        }
    }
    pub fn witness(&self) -> Value {
        json!([self.full, self.bytes.len(), sha(&self.bytes), self.tag])
    }
    fn scoped(&self, root: &Path, mode: u64, tag: &str, scope: [u64; 10]) -> Command {
        self.command(local(root, "wtn-zyme-program"), root, mode, tag, scope)
    }
    fn command(
        &self,
        mut cmd: Command,
        root: &Path,
        mode: u64,
        tag: &str,
        scope: [u64; 10],
    ) -> Command {
        cmd.arg(mode.to_string())
            .arg(root)
            .arg(&self.rev)
            .arg(tag)
            .args(scope.map(|n| n.to_string()));
        cmd
    }
    pub fn host(&self, root: &Path) -> Command {
        self.scoped(root, 78, &self.tag, ALL)
    }
    pub fn prior(&self, root: &Path) -> Command {
        self.command(local(root, "wtn-zyme-prior"), root, 78, &self.tag, ALL)
    }
}

pub fn identities() -> Value {
    let stage = Stage::new();
    let root = stage.dir("identity");
    let prior = local(&root, "wtn-zyme-prior");
    let revision =
        fs::read_to_string(Path::new(prior.get_program()).with_extension("rev")).unwrap();
    let id = |c: &Command| sha(&fs::read(c.get_program()).unwrap());
    let a = id(&prior);
    let b = id(&local(&root, "wtn-zyme-program"));
    assert_ne!(a, b);
    json!([revision.trim(), a, b])
}

pub fn scope(c: &mut Channel) -> Value {
    let stage = Stage::new();
    let root = stage.dir("scope");
    let reference = stage.dir("reference");
    fs::write(root.join("market.deals"), []).unwrap();
    let events = vec![
        [2, 10, 0, 200],
        [3, 11, 0, 80],
        [5, 10, 21, 24],
        [6, 10, 21, 0],
        [5, 10, 24, 8],
        [7, 10, 30, 10],
        [7, 11, 32, 6],
    ];
    let writes = text(&events);
    let reads = b"balance a2\nbalance a10\nbalance a17 c99\nbalance a2\nbalance a10\nbalance a17 c99\nbalance a2\n";
    let full = [writes.as_slice(), reads].concat();
    let rev = sha(&[]);
    let series = json!([3, 7, events[..6], events[6..]]);
    let pattern = json!([2, 7, [[2], [10], [17, 99]]]);
    let f = Frame::new(c, &rev, &series, &pattern, &full);
    let need = [237, 2, 17, 21, 24, 30, 32, 328, 200, 7];
    let expected = [add(&reference, &writes), snapshot(&reference, reads)].concat();
    let preview = c.call(&json!([64, 79, rev, series, pattern, need]));
    assert_eq!(
        preview,
        json!([
            64,
            [78, 3, rev, f.tag],
            [7, 328, 7, writes.len(), full.len()],
            need,
            0
        ])
    );
    let mut denied = 0;
    for i in 0..10 {
        let mut grant = need;
        if matches!(i, 1 | 3 | 5) {
            grant[i] += 1;
        } else {
            grant[i] -= 1;
        }
        let answer = c.call(&json!([64, 79, rev, series, pattern, grant]));
        assert_eq!(answer[4], 1 << i);
        rejected(&mut f.scoped(&root, 78, &f.tag, grant), &root, &f.bytes, 18);
        denied |= 1 << i;
    }
    let checked = c.call(&json!([
        63,
        [
            "run",
            "checked_program",
            [preview, rev, series, pattern, need]
        ]
    ]));
    assert_eq!(
        checked[1]["data"][0][3].as_str().unwrap().as_bytes(),
        f.bytes
    );
    let mut other = pattern.clone();
    other[2][2][1] = 100.into();
    assert_eq!(
        c.call(&json!([
            63,
            [
                "run",
                "checked_program",
                [preview, rev, series, other, need]
            ]
        ]))[1]["fault"],
        "integrity"
    );
    let got = run(&mut f.scoped(&root, 78, &f.tag, need), &f.bytes);
    check_bytes(&got, &expected);
    check_bytes(&history(&root), &writes);
    rejected(&mut f.scoped(&root, 78, &f.tag, need), &root, &f.bytes, 19);
    json!([preview, denied, sha(&got), sha(&writes)])
}

pub fn check(c: &mut Channel) -> Value {
    let stage = Stage::new();
    let root = stage.dir("program");
    let reference = stage.dir("reference");
    fs::write(root.join("market.deals"), []).unwrap();
    let mut events = vec![[2, 0, 0, 8000], [3, 0, 0, 55]];
    events.extend((1..=61).map(|i| [5, 0, i, 11]));
    let writes = text(&events);
    let block = b"balance a0\nbalance a0 c5\nbalance a64\n";
    let reads = [block.as_slice(), block, b"balance a0\nbalance a0 c5\n"].concat();
    let full = [writes.as_slice(), &reads].concat();
    let expected = [add(&reference, &writes), snapshot(&reference, &reads)].concat();
    let rev = sha(&[]);
    let series = json!([
        3,
        63,
        [[2, 0, 0, 8000], [3, 0, 0, 55]],
        [[5, 0, [1, 1], 11]]
    ]);
    let pattern = json!([2, 8, [[0], [0, 5], [64]]]);
    let f = Frame::new(c, &rev, &series, &pattern, &full);
    let mut counts = [0; 6];
    for (index, bound) in [
        (0, 510),
        (0, 479),
        (2, 63),
        (4, 60),
        (7, 8055 + 11 * 61 - 1),
        (8, 7999),
        (9, 62),
    ] {
        let mut scope = ALL;
        scope[index] = bound;
        rejected(&mut f.scoped(&root, 78, &f.tag, scope), &root, &f.bytes, 18);
        counts[0] += 1;
    }
    for mode in [0, 3, 4, 6, 10, 69, 70, 71, 72, 73, 74, 76, 77, 79] {
        rejected(&mut f.scoped(&root, mode, &f.tag, ALL), &root, &f.bytes, 27);
        counts[1] += 1;
    }
    for mut wrong in [
        isolated(&root, 78, &rev, &f.tag, ALL),
        writer(&root, 78, &rev, &f.tag, ALL),
    ] {
        rejected(&mut wrong, &root, &f.bytes, 27);
        counts[1] += 1;
    }
    for key in [
        bind(76, &rev, &full),
        bind(78, &rev, &full),
        bind(78, &rev, &f.bytes),
    ] {
        rejected(&mut f.scoped(&root, 78, &key, ALL), &root, &f.bytes, 31);
        counts[2] += 1;
    }
    for (i, path) in [(0, 1), (1, 1)] {
        let mut altered = decode(&f.bytes);
        altered[i][path] = json!(7);
        rejected(
            &mut f.host(&root),
            &root,
            &serde_json::to_vec(&altered).unwrap(),
            31,
        );
        counts[2] += 1;
    }
    for (bytes, code) in [
        ([f.bytes.as_slice(), b"\n"].concat(), 27),
        ([f.bytes.as_slice(), b"[]"].concat(), 13),
        (vec![0; 65537], 4),
        (
            serde_json::to_vec(&json!([series, [2, 1, [[65536]]]])).unwrap(),
            27,
        ),
        (
            serde_json::to_vec(&json!([series, [2, 65537, [[0]]]])).unwrap(),
            4,
        ),
    ] {
        rejected(&mut f.host(&root), &root, &bytes, code);
        counts[3] += 1;
    }
    let bad = Frame::new(
        c,
        &rev,
        &json!([3, 2, [], [[2, 0, 0, 2], [4, 0, 0, 4]]]),
        &json!([2, 1, [[0]]]),
        b"deposit a0 2\nwithdraw a0 4\nbalance a0\n",
    );
    rejected(&mut bad.host(&root), &root, &bad.bytes, 7);
    counts[3] += 1;
    let mut pair = std::thread::scope(|s| {
        let peer = s.spawn(|| pipe(&mut f.host(&root), &f.bytes));
        [
            pipe(
                &mut isolated(&root, 76, &rev, &bind(76, &rev, &full), ALL),
                &full,
            ),
            peer.join().unwrap(),
        ]
    });
    pair.sort_by_key(|r| !r.status.success());
    assert!(pair[0].status.success() && !pair[1].status.success());
    check_bytes(&pair[0].stdout, &expected);
    assert!(pair[1].stdout.is_empty());
    assert_eq!(decode(&pair[1].stderr), json!([-1, 19, 0]));
    check_bytes(&history(&root), &writes);
    rejected(&mut f.host(&root), &root, &f.bytes, 19);
    let other = stage.dir("solo");
    check_bytes(&run(&mut f.host(&other), &f.bytes), &expected);
    check_bytes(&history(&other), &writes);
    counts[4] += 1;
    let cancel = Frame::new(
        c,
        &sha(&writes),
        &json!([3, 1, [], [[6, 0, 1, 0]]]),
        &json!([2, 1, [[0]]]),
        b"cancel c1 a0\nbalance a0\n",
    );
    let mut child = cancel
        .host(&root)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    drop(child.stdout.take().unwrap());
    std::io::Write::write_all(&mut child.stdin.take().unwrap(), &cancel.bytes).unwrap();
    let lost = child.wait_with_output().unwrap();
    assert!(!lost.status.success());
    assert_eq!(decode(&lost.stderr)[1], 21);
    check_bytes(
        &history(&root),
        &[writes.as_slice(), b"cancel c1 a0\n"].concat(),
    );
    rejected(&mut cancel.host(&root), &root, &cancel.bytes, 19);
    counts[5] += 1;
    json!(counts)
}

pub fn alternate<T>(order: &mut [T], i: usize, mode: impl Fn(&T) -> u64) {
    let current = order.iter().position(|v| mode(v) == 78).unwrap();
    let prior = order.iter().position(|v| mode(v) == 1).unwrap();
    if (current < prior) != i.is_multiple_of(2) {
        order.swap(current, prior);
    }
}

pub fn full(c: &mut Channel) -> Value {
    let rows = workload(65536);
    let asks = (0..65536).map(|i| [0, i % 64, 0, 0]).collect();
    let writes = text(&rows);
    let reads = text(&asks);
    let expanded = [writes.as_slice(), &reads].concat();
    let rev = sha(&[]);
    let tag = bind(76, &rev, &expanded);
    let fit = c.call(&json!([64, 3, rows]));
    let pattern = json!([2, 65536, (0..64).map(|i| [i]).collect::<Vec<_>>()]);
    let program = Frame::new(c, &rev, &fit[2], &pattern, &expanded);
    let mut samples = Samples::default();
    let mut witness = None;
    for i in 0..5 {
        let mut order = [0, 76, 78, 1];
        order.rotate_left(i % 4);
        alternate(&mut order, i, |&v| v);
        for rss in [false, true] {
            let stage = Stage::new();
            if rss {
                order.reverse();
            }
            let mut first: Option<Vec<u8>> = None;
            for mode in order {
                let p = stage.dir(&mode.to_string());
                let got = match mode {
                    0 => {
                        let ack = samples.measure("wtn.add", &mut wtn(&p, "add"), &writes, rss);
                        let answer =
                            samples.measure("wtn.snapshot", &mut wtn(&p, "snapshot"), &reads, rss);
                        [ack, answer].concat()
                    }
                    76 => samples.measure(
                        "view.76",
                        &mut isolated(&p, 76, &rev, &tag, ALL),
                        &expanded,
                        rss,
                    ),
                    78 => samples.measure("program.78", &mut program.host(&p), &program.bytes, rss),
                    1 => samples.measure("prior.78", &mut program.prior(&p), &program.bytes, rss),
                    _ => unreachable!(),
                };
                check_bytes(&history(&p), &writes);
                if let Some(prior) = &first {
                    check_bytes(&got, prior);
                } else {
                    first = Some(got);
                }
            }
            let stamp = json!([
                program.witness(),
                digest(&[&writes, &reads, &first.unwrap()])
            ]);
            if let Some(before) = witness.replace(stamp.clone()) {
                assert_eq!(before, stamp);
            }
        }
    }
    let mut record = samples.result(true);
    record["baseline"] = combined(&record);
    record["program"] = witness.unwrap();
    record
}
