use serde_json::{Value, json};
use std::{
    io::{Read, Write},
    path::PathBuf,
    process::{Child, Command, Stdio},
};
use wtn_zyme::{compile, frontier};

struct Peer(Child);
impl Peer {
    fn start() -> Self {
        Self(
            Command::new(env!("CARGO_BIN_EXE_wtn-zyme"))
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .spawn()
                .unwrap(),
        )
    }
    fn send(&mut self, q: &Value) -> Value {
        self.send_raw(&rmp_serde::to_vec(q).unwrap())
    }
    fn send_raw(&mut self, q: &[u8]) -> Value {
        let w = self.0.stdin.as_mut().unwrap();
        w.write_all(&(q.len() as u32).to_le_bytes()).unwrap();
        w.write_all(q).unwrap();
        w.flush().unwrap();
        let r = self.0.stdout.as_mut().unwrap();
        let mut len = [0; 4];
        r.read_exact(&mut len).unwrap();
        let mut payload = vec![0; u32::from_le_bytes(len) as usize];
        r.read_exact(&mut payload).unwrap();
        rmp_serde::from_slice(&payload).unwrap()
    }
}
impl Drop for Peer {
    fn drop(&mut self) {
        drop(self.0.stdin.take());
        let _ = self.0.wait();
    }
}
#[test]
fn two_process_roundtrip() {
    let mut a = Peer::start();
    let mut b = Peer::start();
    let base = a.send(&json!([]));
    assert_eq!(base[0], 255);
    assert_eq!(base[1], 4);
    assert_eq!(a.send_raw(&[0x90, 0x90]), json!([-1, 13, 1]));
    let example = json!([24, [[[0], 0], [[3], 9], [[5], 25]], [], [34], 16]);
    let r = a.send(&example);
    assert_eq!(r[0], 24);
    assert_eq!(a.send(&json!([16, r[2]])), json!([16, r[3]]));
    let job = json!([1, 0, [r[3]], [[10, 0], [12, 0, 0], [48, 1]]]);
    let lock = a.send(&json!([20, job]));
    assert_eq!(b.send(&json!([22, job])), json!([-1, 28, 0]));
    let imported = b.send(&json!([21, lock[1], lock[2]]));
    assert_eq!(imported[1], lock[2][3]);
    assert_eq!(b.send(&json!([22, job])), json!([0, 1, [], 1]));
    assert_eq!(b.send(&json!([9, 1, [[5], [u64::MAX]]])), json!([-1, 7, 1]));
    assert_eq!(
        b.send(&json!([9, 1, [[11], [12]]])),
        json!([9, 1, [[121], [144]]])
    );
    assert_eq!(b.send(&json!([1, 1, [], [16]])), json!([1, 2, [[0, 256]]]));
}
struct Source(PathBuf);
impl Drop for Source {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}
#[test]
fn positional_stream() {
    let file = Source(std::env::temp_dir().join(format!(
            "zyme-{}-{}.z",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        )));
    let mut f = std::fs::File::create_new(&file.0).unwrap();
    f.write_all(&[10, 0, 10, 1, 44, 48, 10, 0, 10, 1, 35, 54])
        .unwrap();
    drop(f);
    let run = |payload: &[u8]| {
        let mut p = Command::new(env!("CARGO_BIN_EXE_wtn-zyme"))
            .arg("2")
            .arg(&file.0)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        p.stdin.take().unwrap().write_all(payload).unwrap();
        p.wait_with_output().unwrap()
    };
    let req: Vec<u8> = [1u64, 7, 4, 3, u64::MAX, 0]
        .into_iter()
        .flat_map(u64::to_le_bytes)
        .collect();
    let o = run(&req);
    assert!(o.status.success());
    let expected: Vec<u8> = [6u64, 0, 1, 1, u64::MAX, 1]
        .into_iter()
        .flat_map(u64::to_le_bytes)
        .collect();
    assert_eq!(o.stdout, expected);
    let bad = run(&req[..15]);
    assert!(!bad.status.success());
    assert_eq!(bad.stderr, b"[9,0]\n");
}
#[test]
fn fixed_width_and_mask() {
    let table = [(36, 3), (37, 10), (38, 3), (39, 1), (43, 7), (44, 7)];
    for (op, out) in table {
        let p = compile(&[10, 0, 10, 1, op, 48]).unwrap();
        assert_eq!(p.arity(), 2);
        assert_eq!(p.eval(&[]), Err((25, 0)));
        assert_eq!(p.kernel().unwrap().apply(&[10, 3]).unwrap(), [out]);
        assert_eq!(p.eval_with(&[10, 3], &[]).unwrap(), [json!([0, out])]);
        assert_eq!(p.artifact()[0], 4);
    }
    assert!(compile(&[129, 128, 38, 48]).is_err());
    let p = compile(&[10, 0, 10, 1, 38, 48]).unwrap();
    let mut k = p.kernel().unwrap();
    assert_eq!(k.apply(&[4, 0]), Err((7, 2)));
    assert_eq!(k.apply(&[6, 2]).unwrap(), [3]);
    let src = [10, 0, 4, 10, 1, 40, 5, 45, 48];
    let p = compile(&src).unwrap();
    for prefix in 0..src.len() {
        if let Ok(f) = frontier(&src[..prefix]) {
            assert!(f[1].as_array().unwrap().contains(&json!(src[prefix])))
        }
    }
    assert_eq!(p.kernel().unwrap().apply(&[4, 4]).unwrap(), [4]);
    assert_eq!(p.kernel().unwrap().apply(&[1, 2]).unwrap(), [0]);
    assert!(compile(&[10, 1, 11, 1, 0, 48]).is_err());
    assert!(compile(&[129, 130, 41, 54]).is_err());
    assert!(compile(&[18, 48]).unwrap().kernel().is_err());
}
