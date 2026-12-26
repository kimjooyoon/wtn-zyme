use serde_json::{Value, json};
use std::{
    io::{Read, Write},
    path::PathBuf,
    process::{Child, Command, Stdio},
};
use wtn_zyme::{compile, frontier};

#[test]
fn direct_write_plans_match_the_value_path_including_faults_and_literal_rows() {
    let mut typed = wtn_zyme::Agent::open(None).unwrap();
    let mut generic = wtn_zyme::Agent::open(None).unwrap();
    let mut check = |wire: &[u8]| {
        let old = generic.respond(serde_json::from_slice(wire).map_err(|_| (13, 0)));
        let actual = typed.respond_json(wire);
        assert_eq!(
            serde_json::to_vec(&old).unwrap(),
            serde_json::to_vec(&actual).unwrap()
        );
    };
    let mut rows = Vec::new();
    for i in 0..=65536u64 {
        let who = (65535 + i) % 65536;
        let other = (who + 1) % 65536;
        rows.push(match i % 6 {
            0 => [2, who, 0, 1],
            1 => [3, who, 0, 1_000_000_000],
            2 => [4, who, 0, 1_000_000_000 - i],
            3 => [5, who, 65535, 2],
            4 => [6, who, other, 0],
            _ => [7, who, other, 1_000_000_000],
        });
        if matches!(i, 0 | 5 | 17 | 66 | 511 | 65535 | 65536) {
            check(&serde_json::to_vec(&(64, 3, &rows)).unwrap());
        }
    }
    rows.truncate(257);
    for (i, row) in rows.iter_mut().enumerate() {
        row[1] = (i * i % 65536) as u64;
    }
    check(&serde_json::to_vec(&(64, 3, &rows)).unwrap());
    for bad in [
        [1, 0, 0, 0],
        [2, 0, 1, 1],
        [5, 0, 65536, 2],
        [6, 0, 0, 1],
        [7, 9, 9, 2],
        [4, 0, 0, 1_000_000_001],
        [u64::MAX, 0, 0, 0],
    ] {
        *rows.last_mut().unwrap() = bad;
        check(&serde_json::to_vec(&(64, 3, &rows)).unwrap());
    }
    for text in [
        "[64,3,[]]",
        "[64,3,[[2,1,0,2.0]]]",
        "[64,3,[[2,-0,0,2]]]",
        "[64,3,[[2,1,0,2]]]0",
        "[64,3,[[2,1,0,2]],[]]",
        "[64,3,[[2,1,0,2]]",
        "[64,3,[[2,1,0,2,3]]]",
        "[64,3,[[]]]",
        "[64,3,[[2,1,0,2]]]\r\n",
        " [64,3,[[2,1,0,2]]]\n",
        "[]",
    ] {
        check(text.as_bytes())
    }
}

struct Peer(Child);
impl Peer {
    fn start() -> Self {
        Self(
            Command::new(env!("CARGO_BIN_EXE_wtn-zyme"))
                .env("PATH", "")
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
        rmp_serde::from_slice(&self.exchange(q)).unwrap()
    }
    fn exchange(&mut self, q: &[u8]) -> Vec<u8> {
        let w = self.0.stdin.as_mut().unwrap();
        w.write_all(&(q.len() as u32).to_le_bytes()).unwrap();
        w.write_all(q).unwrap();
        w.flush().unwrap();
        let r = self.0.stdout.as_mut().unwrap();
        let mut len = [0; 4];
        r.read_exact(&mut len).unwrap();
        let mut payload = vec![0; u32::from_le_bytes(len) as usize];
        r.read_exact(&mut payload).unwrap();
        payload
    }
}
impl Drop for Peer {
    fn drop(&mut self) {
        drop(self.0.stdin.take());
        let _ = self.0.wait();
    }
}
#[test]
fn capability_bootstrap_and_read_only_guards() {
    let mut p = Peer::start();
    let entry = &p.send(&json!([]))[2]["capabilities"];
    let packet = hex::decode(entry["tx"].as_str().unwrap()).unwrap();
    assert_eq!(
        packet.len(),
        u32::from_le_bytes(packet[..4].try_into().unwrap()) as usize + 4
    );
    assert_eq!(
        rmp_serde::from_slice::<Value>(&packet[4..]).unwrap(),
        entry["request"]
    );
    let menu = p.send_raw(&packet[4..]);
    assert_eq!(menu[0], 56);
    assert_eq!(menu[1]["data"][9][1], "guard");
    assert_eq!(
        p.send(&json!([
            56,
            [8, [20, "excluded"], ["append", "requires", 7]],
            112
        ]))[1]["data"],
        json!([[1, 2]])
    );
    let page = p.send(&json!([56, ["why", "comments"], 180]));
    assert_eq!(page[1]["data"][0][2], "excluded");
    let next = p.send(&json!([entry["continuation"], page[1]["next"]]));
    assert_eq!(next[1]["ref"], page[1]["ref"]);
    assert_eq!(next[1]["data"][0][3], "typed_dag");
    assert_eq!(p.send(&json!([56,{"call":"ledger"}])), json!([-1, 27, 1]));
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

#[test]
fn numeric_catalog_and_packed_frames() {
    fn numeric(x: &Value) -> bool {
        x.is_u64() || x.as_array().is_some_and(|a| a.iter().all(numeric))
    }
    let mut p = Peer::start();
    let info = p.send(&json!([51]));
    assert!(numeric(&info));
    assert_eq!(info[0], 51);
    assert_eq!(info[1], 1);
    assert_eq!(info[3].as_array().unwrap().len(), 9);
    let old = p.send(&json!([28]));
    for (i, job) in info[3].as_array().unwrap().iter().enumerate() {
        let digest: Vec<u8> = serde_json::from_value(job[6].clone()).unwrap();
        assert_eq!(hex::encode(digest), old[1][i][1]);
    }
    assert_eq!(p.send(&json!([0, [129, 48]])), json!([0, 1, []]));
    for tag in [vec![0xc4, 32], vec![0xc5, 0, 32], vec![0xc6, 0, 0, 0, 32]] {
        let mut bytes = vec![0x93, 51, 3];
        bytes.extend(tag);
        bytes.extend([3u64, 1, 10, 0].into_iter().flat_map(u64::to_le_bytes));
        let raw = p.exchange(&bytes);
        assert_eq!(&raw[..8], &[0x93, 51, 3, 0xc6, 0, 0, 0, 16]);
        let words = raw[8..].as_chunks::<8>().0;
        assert_eq!(words[0], 13u64.to_le_bytes());
        bytes.push(0);
        assert_eq!(p.send_raw(&bytes), json!([-1, 13, bytes.len() - 1]));
        bytes.truncate(bytes.len() - 2);
        assert_eq!(p.send_raw(&bytes), json!([-1, 13, bytes.len()]));
    }
    assert_eq!(p.send_raw(&[0x93, 51, 9, 0xc4, 0]), json!([-1, 28, 9]));
    assert_eq!(p.send_raw(&[0x93, 51, 0, 0xc4, 1, 1]), json!([-1, 25, 0]));
    assert_eq!(p.send_raw(&[0x93, 51, 3, 0x90]), json!([-1, 13, 3]));
    assert_eq!(
        p.send_raw(&[0x93, 51, 67, 0xc4, 4, 255, 255, 255, 255]),
        json!([-1, 9, 0])
    );
    assert_eq!(p.send(&json!([1, 1, []])), json!([1, 2, [[0, 1]]]));
}

#[test]
fn packed_ledger_projection() {
    let mut p = Peer::start();
    assert!(
        p.send(&json!([51]))[4]
            .as_array()
            .unwrap()
            .contains(&json!([69, 38]))
    );
    let shape = p.send(&json!([51, 69]));
    assert_eq!(shape[5][0][2], json!([1, 6, 6, 1, 4, 4, 6, 6, 6, 6, 6]));
    let mut packet = vec![0x93, 51, 69, 0xc4, 20, 5, 0];
    packet.extend([
        2, 255, 255, 0, 0, 11, 0, 0, 0, 4, 255, 255, 0, 0, 12, 0, 0, 0,
    ]);
    let reply = p.exchange(&packet);
    assert_eq!(&reply[..8], &[0x93, 51, 69, 0xc6, 0, 0, 0, 14]);
    assert_eq!(&reply[8..], &[1, 11, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
    packet[5] = 0;
    assert_eq!(p.send_raw(&packet), json!([-1, 27, 0]));
    packet[5] = 1;
    assert_eq!(&p.exchange(&packet)[8..], &[1, 0]);
    packet[4] -= 1;
    packet.pop();
    assert_eq!(p.send_raw(&packet), json!([-1, 25, 1]));
}

#[test]
fn typed_event_replies_match_both_encodings() {
    let mut a = wtn_zyme::Agent::open(None).unwrap();
    let mut peer = Peer::start();
    let schema = a.request(&json!([44])).unwrap();
    let forms = schema[1].as_array().unwrap();
    for v in [1, 2] {
        for row in forms {
            for signature in row[3].as_array().unwrap() {
                let mut nodes = Vec::new();
                let mut inputs = Vec::new();
                let mut indices = Vec::new();
                for kind in signature.as_array().unwrap() {
                    let kind = kind.as_u64().unwrap();
                    nodes.push(json!([1, kind.min(3)]));
                    inputs.push(match kind {
                        0 => json!(u64::MAX),
                        1 | 2 => json!(b"a.9-Z"),
                        _ => json!([0, 128, 255, 35]),
                    });
                    if kind >= 4 {
                        nodes.push(json!([kind - 2, nodes.len() - 1]));
                    }
                    indices.push(nodes.len() - 1);
                }
                let i = nodes.len();
                nodes.extend((0..4).map(|_| json!([5, row[0], indices])));
                let src = json!([v, nodes]);
                let pin = a.request(&json!([45, src])).unwrap()[1].clone();
                let request = json!([46, pin, src, inputs]);
                let expected = a.request(&request).unwrap();
                let width = expected[1].as_array().unwrap().len() / 4;
                for j in 0..4 {
                    assert_eq!(expected[2][j], json!([i + j, width * j, width]));
                }
                let wire = peer.exchange(&rmp_serde::to_vec(&request).unwrap());
                assert_eq!(wire, rmp_serde::to_vec(&expected).unwrap());
                assert_eq!(
                    serde_json::to_vec(&a.respond(Ok(request))).unwrap(),
                    serde_json::to_vec(&expected).unwrap()
                );
                let wrong = json!([46, "", src, inputs]);
                assert_eq!(peer.send(&wrong), json!([-1, 31, 0]));
            }
        }
    }
    for (args, code) in [(json!([]), 27), (json!([0]), 23), (json!(vec![0; 8]), 26)] {
        assert_eq!(
            peer.send(&json!([45, [2, [[5, 255, args]]]])),
            json!([-1, code, 0])
        );
    }
}

#[test]
fn event_hex_limit_includes_line_end() {
    let mut a = wtn_zyme::Agent::open(None).unwrap();
    let mut nodes = vec![json!([1, 3]), json!([1, 3])];
    nodes.extend((0..7).map(|_| json!([5, 7, [0]])));
    nodes.push(json!([5, 7, [1]]));
    let src = json!([2, nodes]);
    let pin = a.request(&json!([45, src])).unwrap()[1].clone();
    let send = |a: &mut wtn_zyme::Agent, n: usize| {
        let q = json!([46, pin, src, [vec![255u8; 65535], vec![0u8; n]]]);
        serde_json::to_vec(&a.respond(Ok(q))).unwrap()
    };
    let valid = send(&mut a, 65515);
    assert!(valid.starts_with(b"[46,[99,104,101,99,107,32,102,102,"));
    assert!(valid.ends_with(b",[9,917539,131037]]]"));
    assert_eq!(send(&mut a, 65516), b"[-1,4,9]");
}
