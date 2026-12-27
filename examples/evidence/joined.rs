use super::{
    Channel,
    disk::{Rows, text},
    host::*,
    judge::sha,
};
use serde_json::{Value, json};
use std::{
    fs,
    path::Path,
    process::{Command, Stdio},
};
pub(super) mod program;

fn writer(root: &Path, mode: u64, rev: &str, seal: &str, scope: [u64; 10]) -> Command {
    let mut cmd = host(root, mode);
    cmd.arg(rev).arg(seal).args(scope.map(|v| v.to_string()));
    cmd
}
fn isolated(root: &Path, mode: u64, rev: &str, seal: &str, scope: [u64; 10]) -> Command {
    let mut cmd = local(root, "wtn-zyme-view");
    cmd.arg(mode.to_string())
        .arg(root)
        .arg(rev)
        .arg(seal)
        .args(scope.map(|v| v.to_string()));
    cmd
}
pub(super) fn bind(mode: u64, rev: &str, bytes: &[u8]) -> String {
    sha(&[&[64, 1, mode as u8][..], &hex::decode(rev).unwrap(), bytes].concat())
}

pub struct Plan {
    pub bytes: Vec<u8>,
    pub program: program::Frame,
    pub reads: Value,
    pub writes: Value,
    cut: usize,
    sealed: [String; 2],
    rev: String,
}
impl Plan {
    pub fn new(c: &mut Channel, rows: &Rows, questions: &Rows) -> Self {
        Self::at(c, rows, questions, sha(&[]))
    }
    pub fn at(c: &mut Channel, rows: &Rows, questions: &Rows, rev: String) -> Self {
        let data = text(rows);
        let cut = data.len();
        let bytes = [data, text(questions)].concat();
        let asks: Vec<_> = questions.iter().map(|r| [r[1]]).collect();
        let writes = c.call(&json!([64, 3, rows]));
        assert_eq!(writes[0], 64);
        assert_eq!(writes[2][0], 3);
        assert_eq!(writes[1][0], rows.len());
        assert_eq!(writes[1][3], serde_json::to_vec(rows).unwrap().len());
        assert_eq!(writes[1][4], serde_json::to_vec(&writes[2]).unwrap().len());
        let selected = c.call(&json!([64, 1, asks]));
        let header = c.call(&json!([64, 2, asks]));
        let size = |v: &Value| serde_json::to_vec(v).unwrap().len();
        let mut replay = wtn_zyme::book::post::Reads::default();
        for &[id] in &asks {
            replay.push(id.try_into().unwrap(), None).unwrap();
        }
        let layout = replay.layout();
        assert_eq!(layout[0], asks.len());
        assert_eq!(layout[2], 0);
        assert!(replay.replay().eq(asks.iter().map(|a| (a[0] as u16, None))));
        for path in [&selected, &header] {
            assert_eq!(path[0], 64);
            assert_eq!(
                path[1],
                json!([asks.len(), layout[1], size(&json!(asks)), size(&path[2])])
            );
        }
        let mut sizes = Vec::new();
        let debit: u64 = rows.iter().map(|r| r[3]).sum();
        let sealed = [74, 76].map(|m| {
            let key = bind(m, &rev, &bytes);
            let out = c.call(&json!([64, m, rev, rows, asks]));
            assert_eq!(out[0], 64);
            assert_eq!(out[1], json!([m, 3, rev, key]));
            assert_eq!(
                out[2],
                json!([rows.len(), debit, asks.len(), cut, bytes.len()])
            );
            check_bytes(out[3].as_str().unwrap().as_bytes(), &bytes);
            assert_eq!(out, c.call(&json!([64, m, rev, rows, selected[2]])));
            assert_eq!(out, c.call(&json!([64, m, rev, writes[2], selected[2]])));
            let summary = c.call(&json!([64, m, rev, rows, header[2]]));
            assert_eq!(summary, json!([64, out[1], out[2], null]));
            assert_eq!(summary, c.call(&json!([64, m, rev, writes[2], header[2]])));
            sizes.push([size(&out), size(&summary)]);
            key
        });
        assert_eq!(sizes[0], sizes[1]);
        let program = program::Frame::new(c, &rev, &writes[2], &header[2], &bytes);
        let reads = json!([layout, selected[1], header[1][3], sizes[0]]);
        Self {
            bytes,
            program,
            cut,
            sealed,
            rev,
            reads,
            writes: writes[1].clone(),
        }
    }
    pub fn host(&self, root: &Path, mode: u64) -> Command {
        let key = match mode {
            74 => &self.sealed[0],
            76 => &self.sealed[1],
            _ => panic!(),
        };
        writer(root, mode, &self.rev, key, ALL)
    }
    pub fn view(&self, root: &Path) -> Command {
        isolated(root, 76, &self.rev, &self.sealed[1], ALL)
    }
    pub fn receipt(&self, got: &[u8], ack: &[u8], answer: &[u8]) -> Value {
        let (a, b) = got.split_at(ack.len());
        check_bytes(a, ack);
        check_bytes(b, answer);
        let (write, read) = self.bytes.split_at(self.cut);
        digest(&[write, a, read, b])
    }
}

fn rejected(cmd: &mut Command, p: &Path, body: &[u8], tag: u64) {
    let before = history(p);
    let out = pipe(cmd, body);
    assert!(!out.status.success() && out.stdout.is_empty());
    let v = decode(&out.stderr);
    assert!(v[0] == -1 && v[1] == tag, "{v} != {tag}");
    check_bytes(&history(p), &before)
}

pub fn check(c: &mut Channel) -> Value {
    exercise(c, false)
}

pub fn check_view(c: &mut Channel) -> Value {
    exercise(c, true)
}

fn exercise(c: &mut Channel, narrow: bool) -> Value {
    let stage = Stage::new();
    let reference = stage.dir("ref");
    let mut events = vec![[2, 0, 0, 8000], [3, 0, 0, 55]];
    events.extend((1..=61).map(|i| [5, 0, i, 11]));
    let writes = text(&events);
    let reads = b"balance a0\nbalance a0 c5\nbalance a64\nbalance a0 c5\nbalance a1\n";
    let body = [writes.as_slice(), reads].concat();
    let expected = [add(&reference, &writes), snapshot(&reference, reads)].concat();
    let asks = json!([[0], [0, 5], [64], [0, 5], [1]]);
    let rev = sha(&[]);
    let post = sha(&writes);
    let mut count = [0; 5];
    let modes: &[u64] = if narrow { &[76] } else { &[74, 76] };
    for &mode in modes {
        let root = stage.dir(&mode.to_string());
        let writer = |path: &Path, m, rev: &str, key: &str, scope| {
            if narrow {
                isolated(path, m, rev, key, scope)
            } else {
                writer(path, m, rev, key, scope)
            }
        };
        fs::write(root.join("market.deals"), []).unwrap();
        let key = bind(mode, &rev, &body);
        let plan = c.call(&json!([64, mode, rev, events, asks]));
        assert_eq!(plan[1], json!([mode, 3, rev, key]));
        check_bytes(plan[3].as_str().unwrap().as_bytes(), &body);
        for (index, bound) in [(0, 510), (2, 63), (7, 55), (8, 7999), (9, 62)] {
            let mut scope = ALL;
            scope[index] = bound;
            rejected(
                &mut writer(&root, mode, &rev, &key, scope),
                &root,
                &body,
                18,
            );
            count[0] += 1;
        }
        if narrow {
            for other in [0, 3, 4, 6, 10, 69, 70, 71, 72, 73, 74, 75, 77, 78] {
                rejected(&mut writer(&root, other, &rev, &key, ALL), &root, &body, 27);
            }
        }
        for (id, tag) in [
            (mode, bind(mode, &post, &body)),
            (mode, bind(mode, &rev, &writes)),
            (mode, bind(150 - mode, &rev, &body)),
        ] {
            rejected(&mut writer(&root, id, &rev, &tag, ALL), &root, &body, 31);
            count[1] += 1;
        }
        for (bytes, code) in [
            (b"deposit a0 2\nbalance a0\npay a0 a1 3\n".as_slice(), 27),
            (b"deposit a0 2\nbalance a0\nbalance a65536\n", 27),
            (b"deposit a0 2\nbalance a0", 27),
            (b"deposit a0 2\n", 27),
            (b"deposit a0 2\nwithdraw a0 4\nbalance a0\n", 7),
        ] {
            rejected(
                &mut writer(&root, mode, &rev, &bind(mode, &rev, bytes), ALL),
                &root,
                bytes,
                code,
            );
            count[2] += 1;
        }
        let mut stream = Vec::from(b"deposit a0 2\n".as_slice());
        stream.extend(b"balance a0\n".repeat(65535));
        stream.extend(b"balance a65535 c65535\n");
        let tag = bind(mode, &rev, &stream);
        let mut limited = ALL;
        limited[2] = 65534;
        rejected(
            &mut writer(&root, mode, &rev, &tag, limited),
            &root,
            &stream,
            18,
        );
        let i = stream.len() - 2;
        stream[i] = b'4';
        rejected(
            &mut writer(&root, mode, &rev, &tag, ALL),
            &root,
            &stream,
            31,
        );
        stream.extend(b"balance a0\n");
        rejected(
            &mut writer(&root, mode, &rev, &bind(mode, &rev, &stream), ALL),
            &root,
            &stream,
            4,
        );
        let cmd = || writer(&root, mode, &rev, &key, ALL);
        let mut results = std::thread::scope(|s| {
            let peer = s.spawn(|| pipe(&mut cmd(), &body));
            [pipe(&mut cmd(), &body), peer.join().unwrap()]
        });
        results.sort_by_key(|r| !r.status.success());
        assert!(results[0].status.success() && results[0].stderr.is_empty());
        check_bytes(&results[0].stdout, &expected);
        assert!(!results[1].status.success() && results[1].stdout.is_empty());
        assert_eq!(decode(&results[1].stderr), json!([-1, 19, 0]));
        check_bytes(&history(&root), &writes);
        count[3] += 1;
        let lost = b"cancel c1 a0\nbalance a0\n";
        let pin = bind(mode, &post, lost);
        let follow = || writer(&root, mode, &post, &pin, ALL);
        let mut child = follow()
            .stdin(Stdio::piped())
            .stderr(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        drop(child.stdout.take().unwrap());
        std::io::Write::write_all(&mut child.stdin.take().unwrap(), lost).unwrap();
        let out = child.wait_with_output().unwrap();
        assert!(!out.status.success());
        assert_eq!(decode(&out.stderr)[1], 21);
        check_bytes(
            &history(&root),
            &[writes.as_slice(), b"cancel c1 a0\n"].concat(),
        );
        rejected(&mut follow(), &root, lost, 19);
        count[4] += 1;
    }
    json!(count)
}
