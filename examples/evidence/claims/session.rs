use super::*;
use std::{
    io::{BufRead, BufReader},
    process::{Child, Output},
    time::Instant,
};

pub(super) const CEILING: Grant = {
    let mut cap = market::LIMITS;
    cap[0] = 259;
    cap
};

fn start(root: &Path, p: &Plan, ceiling: Grant) -> Command {
    let mut cmd = local(root, BIN);
    cmd.arg("96")
        .arg(root)
        .arg(&p.rev)
        .arg(std::str::from_utf8(&p.frame).unwrap())
        .args(ceiling.map(|n| n.to_string()));
    cmd
}

fn read(child: &mut Child) -> Vec<u8> {
    let mut bytes = Vec::new();
    BufReader::new(child.stdout.as_mut().unwrap())
        .read_until(b'\n', &mut bytes)
        .unwrap();
    bytes
}

fn begin(cmd: &mut Command, p: &Plan) -> Child {
    let mut child = cmd
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    check_bytes(&read(&mut child), &line(&p.request[2]));
    child
}

fn finish(mut child: Child, ack: &[u8]) -> Output {
    let mut tx = child.stdin.take().unwrap();
    tx.write_all(ack).unwrap();
    drop(tx);
    child.wait_with_output().unwrap()
}

fn require(out: Output) -> Vec<u8> {
    assert!(
        out.status.success() && out.stderr.is_empty(),
        "{:?}",
        out.stderr
    );
    out.stdout
}

pub(super) fn pipeline(
    root: &Path,
    p: &Plan,
    ack: &[u8],
    rss: bool,
) -> (Vec<u8>, u64, Option<Vec<u64>>) {
    let mut cmd = start(root, p, CEILING);
    if rss {
        let meter = root.join("rss");
        let child = begin(&mut meter_command(&cmd, &meter), p);
        let out = require(finish(child, ack));
        let bytes = peak(&meter);
        return (out, bytes, Some(vec![bytes]));
    }
    let t = Instant::now();
    let child = begin(&mut cmd, p);
    let until = t.elapsed().as_nanos() as u64;
    let out = require(finish(child, ack));
    let elapsed = t.elapsed().as_nanos() as u64;
    (out, elapsed, Some(vec![until, elapsed - until]))
}

fn refused(out: Output, code: u64) {
    assert!(!out.status.success() && out.stdout.is_empty());
    let fault = decode(&out.stderr);
    assert_eq!(fault[0], -1);
    assert_eq!(fault[1], code, "{fault}");
}

fn bad_frames(root: &Path, p: &Plan, ack: &[u8]) -> Vec<u64> {
    let first = history(root);
    let mut broader = p.grant;
    broader[7] += 1;
    let mut short = p.grant;
    short[7] -= 1;
    let mut faults = Vec::new();
    for (bytes, code) in [
        (vec![], 18),
        (ack[..ack.len() - 1].to_vec(), 27),
        ([ack, ack].concat(), 27),
        ([ack, b"\n"].concat(), 27),
        (line(&json!([92, sha(&[]), p.grant])), 31),
        (line(&json!([92, p.tag, short])), 18),
        (line(&json!([92, p.tag, broader])), 18),
        (line(&json!([94, 0, 33])), 4),
        (line(&json!([94, p.grant[9], 1])), 4),
        (line(&json!([97, 0, 1])), 18),
        (vec![b' '; 193], 4),
        (b"[94, 0,1]\n".to_vec(), 27),
    ] {
        let child = begin(&mut start(root, p, CEILING), p);
        refused(finish(child, &bytes), code);
        check_bytes(&history(root), &first);
        faults.push(code);
    }
    faults
}

fn stale(root: &Path, p: &Plan, ack: &[u8]) {
    let initial = history(root);
    let file = root.join("market.deals");
    let mut child = begin(&mut start(root, p, CEILING), p);
    let guard = fs::File::open(&file).unwrap();
    guard.try_lock().unwrap();
    drop(guard);
    add(root, b"deposit a2 1\n");
    let after = history(root);
    child
        .stdin
        .as_mut()
        .unwrap()
        .write_all(b"[94,0,1]\n")
        .unwrap();
    assert_eq!(decode(&read(&mut child))[2], p.tag);
    refused(finish(child, ack), 19);
    check_bytes(&history(root), &after);
    install(root, &initial);
    let child = begin(&mut start(root, p, CEILING), p);
    let mtime = fs::metadata(&file).unwrap().modified().unwrap();
    let mut changed = initial.clone();
    let pos = changed.iter().position(|b| *b == b'7').unwrap();
    changed[pos] = b'8';
    install(root, &changed);
    fs::File::options()
        .write(true)
        .open(&file)
        .unwrap()
        .set_modified(mtime)
        .unwrap();
    assert_eq!(fs::metadata(&file).unwrap().modified().unwrap(), mtime);
    refused(finish(child, ack), 19);
    check_bytes(&history(root), &changed);
    install(root, &initial);
    let child = begin(&mut start(root, p, CEILING), p);
    fs::rename(&file, root.join("moved")).unwrap();
    install(root, &initial);
    refused(finish(child, ack), 18);
    check_bytes(&history(root), &initial);
}

pub(super) fn check(c: &mut Channel, initial: &[u8], p: &Plan) -> (Vec<u8>, Value) {
    let raw = c.call(&p.request);
    let ack = line(&json!([92, p.tag, p.grant]));
    check_bytes(raw[3].as_str().unwrap().as_bytes(), &ack);
    let stage = Stage::new();
    let root = stage.dir("session");
    install(&root, initial);
    for i in 0..10 {
        let mut wrong = CEILING;
        wrong[i] ^= 1;
        reject(&root, start(&root, p, wrong), &[], 18);
    }
    let faults = bad_frames(&root, p, &ack);
    stale(&root, p, &ack);
    let old = begin(&mut start(&root, p, CEILING), p);
    let mut current = begin(&mut start(&root, p, CEILING), p);
    let n = p.grant[9] as usize;
    let mut terms = Vec::new();
    let mut pages = 0;
    for at in (0..n).step_by(32) {
        let query = line(&json!([94, at, 32]));
        current.stdin.as_mut().unwrap().write_all(&query).unwrap();
        let page = decode(&read(&mut current));
        let end = n.min(at + 32);
        assert_eq!(
            page,
            json!([64, 94, p.tag, at, page[4], (end < n).then_some(end)])
        );
        let rows: Vec<(u16, u32, u8)> = serde_json::from_value(page[4].clone()).unwrap();
        assert_eq!(rows.len(), end - at);
        for (id, amount, side) in rows {
            terms.extend(id.to_le_bytes());
            terms.extend(amount.to_le_bytes());
            terms.push(side);
        }
        pages += 1;
    }
    assert_eq!(sha(&terms), p.request[2][3][1]);
    check_bytes(&history(&root), initial);
    let result = require(finish(current, &ack));
    let oracle = stage.dir("expected");
    install(&oracle, initial);
    let expected = [add(&oracle, &p.writes), snapshot(&oracle, p.questions)].concat();
    check_bytes(&result, &expected);
    let after = history(&oracle);
    check_bytes(&history(&root), &after);
    refused(finish(old, &ack), 19);
    check_bytes(&history(&root), &after);
    install(&root, initial);
    let mut lost = begin(&mut start(&root, p, CEILING), p);
    drop(lost.stdout.take());
    refused(finish(lost, &ack), 21);
    check_bytes(&history(&root), &after);
    let receipt = json!({"v":1,"graph":[726,727,728,678],"ceiling":CEILING,"pages":pages,
        "refused":faults,"scope":10,"stale":[19,19,18],"winner":1,"uncertain":21,
        "wire":[p.frame.len(),ack.len()],"applied":digest(&[&after,&result]),"retry":false,"dispatch":false});
    (ack, receipt)
}
