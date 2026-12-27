use super::{
    draft::{bytes, checked, probe},
    *,
};

const N: u32 = 3500;
const READ: &[u8] = b"balance a65535\n";

pub(super) fn pipeline(
    root: &Path,
    p: &Plan,
    rss: bool,
    direct: bool,
) -> (Vec<u8>, u64, Option<Vec<u64>>) {
    let mut limits = p.grant;
    limits[0] = 3;
    let (result, x) = observe(&mut probe(84, root, &p.rev, limits), &p.frame, rss);
    let draft = decode(&result);
    assert_eq!(draft, p.request[2]);
    if direct {
        let (out, y) = observe(&mut p.command(root, 88, p.grant, &p.tag), &result, rss);
        return (out, if rss { x.max(y) } else { x + y }, Some(vec![x, y]));
    }
    let approved = json!([64, 85, draft, p.tag, p.grant]);
    let (prepared, y) = observe(
        zyme()
            .arg("0")
            .env("HOME", root)
            .env("LINES_KEYS", root.join("keys"))
            .env("LINES_CACHE", root.join("cache")),
        &line(&approved),
        rss,
    );
    let answer = decode(&prepared);
    assert_eq!(answer[1], draft[2]);
    let frame = answer[3].as_str().unwrap().as_bytes();
    assert_eq!(frame, p.frame);
    let (out, z) = observe(&mut p.submit(root), frame, rss);
    (
        out,
        if rss { x.max(y).max(z) } else { x + y + z },
        Some(vec![x, y, z]),
    )
}

fn controls(root: &Path, p: &Plan, scan: Grant, explicit: &[u8], swapped: &str) -> Value {
    let fields = [
        (0, 257),
        (0, 258),
        (0, 3),
        (7, p.grant[7] - 1),
        (8, p.grant[8] - 1),
        (9, u64::from(N) - 1),
        (3, p.grant[3] + 1),
        (4, p.grant[4] - 1),
    ];
    for (field, v) in fields {
        let mut narrow = p.grant;
        narrow[field] = v;
        reject(root, p.command(root, 86, narrow, &p.tag), &p.frame, 18);
    }
    reject(root, p.command(root, 86, p.grant, swapped), &p.frame, 31);
    reject(root, p.submit(root), explicit, 31);
    reject(root, p.submit(root), b"[65535,65280,537,65536,3499]", 31);
    reject(root, p.submit(root), b"[65535,[65280,65280]]", 27);
    reject(root, probe(84, root, &p.rev, p.grant), &p.frame, 18);
    reject(root, probe(82, root, &p.rev, scan), explicit, 4);
    let after = [history(root), p.writes.clone()].concat();
    let mut proc = p
        .submit(root)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    drop(proc.stdout.take());
    proc.stdin.take().unwrap().write_all(&p.frame).unwrap();
    let lost = proc.wait_with_output().unwrap();
    assert!(!lost.status.success());
    assert_eq!(decode(&lost.stderr)[1], 21);
    check_bytes(&history(root), &after);
    reject(root, probe(84, root, &p.rev, scan), &p.frame, 19);
    reject(root, p.submit(root), &p.frame, 19);
    json!({"scope":fields.len(),"stale":19,"uncertain":21,"previous":4,"duplicate":27,"ordered":31,"committed":sha(&after)})
}

fn tag_for(rev: &str, frame: &[u8], terms: &[(u16, u32)], grant: Grant) -> (String, String) {
    let mut pairs = Vec::new();
    for &(id, bond) in terms {
        pairs.extend(id.to_le_bytes());
        pairs.extend(bond.to_le_bytes());
    }
    let digest = sha(&pairs);
    let mut payload = (frame.len() as u32).to_le_bytes().to_vec();
    payload.extend(frame);
    payload.extend(hex::decode(&digest).unwrap());
    for word in grant {
        payload.extend(word.to_le_bytes());
    }
    (digest, bind(86, rev, &payload))
}

pub(super) fn check(c: &mut Channel) -> (Vec<u8>, Plan, Value) {
    let stage = Stage::new();
    let root = stage.dir("scan");
    let mut pairs: Vec<_> = (0..N)
        .map(|i| {
            let id = ((537 * i + 65280) % 65536) as u16;
            let reward = (i * i + 347 * i + 703) % 10819 + 2;
            (id, 4 * reward)
        })
        .collect();
    let ids: Vec<_> = pairs.iter().map(|p| p.0).collect();
    let total = pairs.iter().map(|x| u64::from(x.1)).sum::<u64>();
    let peak = pairs.iter().map(|x| u64::from(x.1)).max().unwrap();
    let sum = total / 4;
    let mut source = format!(
        "grant a65535 {sum}\ndeposit a65535 {}\ndeposit a1 {sum}\n",
        3 * sum
    );
    let mut rows = String::new();
    for &(id, bond) in &pairs {
        writeln!(source, "offer c{id} a1 {}", bond / 4).unwrap();
        writeln!(rows, "claim c{id} a65535").unwrap();
    }
    add(&root, source.as_bytes());
    let initial = history(&root);
    check_bytes(&initial, source.as_bytes());
    let rev = sha(&initial);
    let explicit = bytes(&json!([65535, ids]));
    let selector = json!([65535, 65280, 537, 65536, N]);
    let frame = bytes(&selector);
    let scan = [3, 65535, 65535, 0, 65535, 0, 0, total, peak, u64::from(N)];
    let mut grant = scan;
    grant[0] = 259;
    grant[3] = u64::from(*ids.iter().min().unwrap());
    grant[4] = u64::from(*ids.iter().max().unwrap());
    let (terms, tag) = tag_for(&rev, &frame, &pairs, grant);
    let header = json!([86, 3, rev, tag]);
    let plan = json!([64, 84, header, selector, terms, grant]);
    assert_eq!(checked(84, &root, &rev, scan, &explicit), plan);
    assert_eq!(checked(84, &root, &rev, scan, &frame), plan);
    assert_eq!(c.call(&json!([64, 84, rev, 65535, pairs])), plan);
    let request = json!([64, 85, plan, tag, grant]);
    let built = c.call(&request);
    let sizes = json!([N, total, 1, rows.len(), rows.len() + READ.len()]);
    assert_eq!(
        built,
        json!([64, header, sizes, std::str::from_utf8(&frame).unwrap()])
    );
    let task = c.call(&json!([63, ["run", "claim_verify", [plan, tag, grant]]]));
    assert_eq!(task[1]["data"], json!([built]));
    let p = Plan {
        mode: 86,
        questions: READ,
        request,
        frame,
        grant,
        tag,
        rev,
        writes: rows.into_bytes(),
    };
    let (left, right) = pairs.split_at_mut(1);
    std::mem::swap(&mut left[0].1, &mut right[0].1);
    let (_, swapped) = tag_for(&p.rev, &p.frame, &pairs, grant);
    assert_ne!(p.tag, swapped);
    let refused = controls(&root, &p, scan, &explicit, &swapped);
    let proof = json!({"v":1,"graph":[704,705,706,707,711],"refused":refused,"n":N,
        "wire":[explicit.len(),p.frame.len(),bytes(&plan).len()],"terms":terms,
        "dispatch":false,"retry":false});
    (initial, p, proof)
}

pub(super) fn direct(initial: &[u8], p: &Plan) -> Value {
    let stage = Stage::new();
    let root = stage.dir("direct");
    let input = bytes(&p.request[2]);
    let cmd = || p.command(&root, 88, p.grant, &p.tag);
    let bad_tag = || p.command(&root, 88, p.grant, &p.rev);
    reject(&root, bad_tag(), &input, 31);
    install(&root, initial);
    let mut narrow = p.grant;
    narrow[7] -= 1;
    reject(&root, p.command(&root, 88, narrow, &p.tag), &input, 18);
    reject(&root, bad_tag(), &input, 31);
    let mut changed = p.request[2].clone();
    changed[4] = json!("00".repeat(32));
    reject(&root, cmd(), &bytes(&changed), 31);
    reject(&root, cmd(), &[input.as_slice(), b"\n"].concat(), 27);
    reject(
        &root,
        cmd(),
        &vec![b' '; wtn_zyme::book::selection::MAX_DRAFT + 1],
        4,
    );
    let (one, two) = std::thread::scope(|workers| {
        let other = workers.spawn(|| pipe(&mut cmd(), &input));
        (pipe(&mut cmd(), &input), other.join().unwrap())
    });
    let (won, lost) = if one.status.success() {
        (one, two)
    } else {
        (two, one)
    };
    assert!(won.status.success() && won.stderr.is_empty());
    assert!(!lost.status.success() && lost.stdout.is_empty());
    assert_eq!(decode(&lost.stderr), json!([-1, 19, 0]));
    reject(&root, cmd(), &input, 19);
    let ledger = history(&root);
    check_bytes(&ledger, &[initial, &p.writes].concat());
    json!({"graph":[706,712,711],"winner":1,"refused":[31,18,31,31,27,4,19,19],"applied":digest(&[&ledger,&won.stdout])})
}
