#[test]
fn compile_scattered_commit_from_kernel_or_rows_without_dispatch() {
    use wtn_zyme::book::{fused, post};
    let mut a = fresh();
    let info = all(&mut a, json!(["show", "commit_scatter"]));
    let plan = &info[1];
    let host = all(&mut a, json!(["show", plan["host"]]));
    assert_eq!(host[0][2], "needs_bridge");
    assert_eq!(host[1]["compile"], info[0][0]);
    assert_eq!(host[1]["retry"], false);
    let abi: Value = serde_json::from_str(include_str!("../../bridge/protocol.json")).unwrap();
    assert!(abi["argv"].as_array().unwrap().contains(&host[1]["argv"]));
    assert_eq!(abi["matched"]["fused"]["max"], plan["max"]);
    let mut q = info[2]["example"].clone();
    let out = a.request(&q).unwrap();
    let task=a.tool(&json!({"call":"task","args":["run",info[2]["task"],[q[2],q[3],q[4],q[5]]],"tokens":768,"remaining":4096}));
    assert_eq!(task["data"], json!([out]));
    let job: Value = serde_json::from_str(include_str!("../../bridge/program.json")).unwrap();
    let inputs = json!([[2, 9, 0, 2, 4], [5, 9, 20, 2, 1]]);
    assert_eq!(
        a.request(&json!([64, 104, q[2], job, inputs, q[4], q[5]]))
            .unwrap(),
        out
    );
    let bytes = hex::decode(out[3].as_str().unwrap()).unwrap();
    let pin = [0xaa; 32];
    let tag = post::seal(104, &pin, &bytes);
    assert_eq!(out[1], json!([104, 3, q[2], hex::encode(tag)]));
    assert_eq!(out[2], json!([2, 9, 4, 3, bytes.len()]));
    assert_eq!(out[4], false);
    let f = fused::Commit::open(&bytes, &pin, &tag).unwrap();
    assert_eq!(
        f.writes().collect::<Result<Vec<_>, _>>().unwrap(),
        [[2, 9, 0, 6], [5, 9, 20, 3]]
    );
    assert!(
        f.reads()
            .queries()
            .eq([(9, None), (9, Some(20)), (9, None), (65535, None)])
    );
    for cap in [0, bytes.len() * 2 - 1, bytes.len() * 2] {
        q[5] = json!(cap);
        let mut expected = out.clone();
        if cap < bytes.len() * 2 {
            expected[3] = Value::Null;
        }
        assert_eq!(a.request(&q).unwrap(), expected);
    }
    for i in 0..bytes.len() {
        let mut bad = bytes.clone();
        bad[i] ^= 1;
        assert!(fused::Commit::open(&bad, &pin, &tag).is_err());
        assert!(fused::Commit::open(&bytes[..i], &pin, &tag).is_err());
    }
    let forged = [0x55; 32];
    assert!(fused::Commit::open(&bytes, &forged, &post::seal(104, &forged, &bytes)).is_err());
    let mut over = bytes.clone();
    over.push(0);
    assert!(fused::Commit::open(&over, &pin, &post::seal(104, &pin, &over)).is_err());
}

#[test]
fn fused_maximum_extent_and_exact_word_domains() {
    use wtn_zyme::book::{fused, post};
    let mut a = fresh();
    let rev = "00".repeat(32);
    let rows = json!([
        [2, 65535, 0, 1_000_000_000],
        [3, 0, 0, 1],
        [4, 0, 0, 1],
        [5, 0, 65535, 2],
        [6, 0, 65535, 0],
        [7, 65535, 0, 2]
    ]);
    let q = json!([[65535, 65535], [0], [0, 0]]);
    let read = |x: &Value| hex::decode(x[3].as_str().unwrap()).unwrap();
    let make = |w: &Value| json!([64, 104, rev, w, q, 2 * fused::MAX_BYTES]);
    let bytes = read(&a.request(&make(&rows)).unwrap());
    let open = |raw: &[u8]| {
        let pin = [0; 32];
        fused::Commit::open(raw, &pin, &post::seal(104, &pin, raw))
            .unwrap()
            .writes()
            .collect::<Result<Vec<_>, _>>()
    };
    assert_eq!(json!(open(&bytes).unwrap()), rows);
    let mut bad = bytes.clone();
    let n = bad.len();
    bad[n - 8..].copy_from_slice(&(5u64 | (2 << 34)).to_le_bytes());
    assert_eq!(open(&bad), Err((27, 5)));
    let reads = (0..65536).map(|i| [i % 256]).collect::<Vec<_>>();
    let huge = json!([
        64,
        104,
        rev,
        [3, 65536, [], [[2, 0, 0, 1]]],
        reads,
        2 * fused::MAX_BYTES
    ]);
    let big = read(&a.request(&huge).unwrap());
    assert_eq!(big.len(), fused::MAX_BYTES);
    assert_eq!(
        fused::extent(*big.first_chunk().unwrap()).unwrap(),
        big.len()
    );
    assert_eq!(open(&big).unwrap().len(), 65536);
    for v in [
        make(&json!([])),
        make(&json!([[0, 1, 0, 0]])),
        make(&json!([[7, 0, 0, 2]])),
        make(&json!([[2, 65536, 0, 5]])),
        make(&json!([[2, 1, 0, 1_000_000_001]])),
        json!([64, 104, rev, rows, [], 4]),
        json!([
            64,
            104,
            rev,
            rows,
            (0..257).map(|i| [i]).collect::<Vec<_>>(),
            0
        ]),
    ] {
        assert!(a.request(&v).is_err());
    }
}

fn direct_emit(args: &Value, frame: &Value, approved: &str, cap: usize) -> std::process::Output {
    use std::{
        io::Write,
        process::{Command, Stdio},
    };
    let mut proc = Command::new(env!("CARGO_BIN_EXE_wtn-zyme"))
        .args([
            args[0].to_string(),
            args[1].to_string(),
            approved.to_owned(),
            cap.to_string(),
        ])
        .env_clear()
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    proc.stdin
        .take()
        .unwrap()
        .write_all(&serde_json::to_vec(frame).unwrap())
        .unwrap();
    proc.wait_with_output().unwrap()
}

#[test]
fn direct_frame_has_a_detached_seal_and_a_hard_output_budget() {
    let mut a = fresh();
    let plan = all(&mut a, json!(["show", "commit_scatter"]));
    let mut q = plan[2]["example"].clone();
    let full = a.request(&q).unwrap();
    let mut no_hex = full.clone();
    no_hex[3] = Value::Null;
    let bytes = hex::decode(full[3].as_str().unwrap()).unwrap();
    let seal = full[1][3].as_str().unwrap();
    let tag: [u8; 32] = hex::decode(seal).unwrap().try_into().unwrap();
    assert!(a.prepare_commit(&q).is_err());
    q[5] = 0.into();
    let program = a.prepare_commit(&q).unwrap();
    assert_eq!(program.header(), no_hex);
    assert_eq!(program.release(&tag, bytes.len()).unwrap(), bytes);
    assert_eq!(
        a.prepare_commit(&q).unwrap().release(&tag, bytes.len() - 1),
        Err((4, bytes.len()))
    );
    assert_eq!(
        a.prepare_commit(&q).unwrap().release(&[0; 32], bytes.len()),
        Err((31, 0))
    );
    let emit = |frame: &Value, approved: &str, cap: usize| {
        let args = &plan[3]["emit"]["argv"];
        direct_emit(args, frame, approved, cap)
    };
    let other = all(&mut a, json!(["show", "commit_phases"]));
    let omitted = direct_emit(&other[3]["emit"]["argv"], &q, seal, bytes.len());
    assert!(!omitted.status.success() && omitted.stdout.is_empty());
    let ok = emit(&q, seal, bytes.len());
    assert!(ok.status.success() && ok.stderr.is_empty());
    assert_eq!(ok.stdout, bytes);
    let mut edited = q.clone();
    edited[4][3][0] = 1.into();
    for hold in [
        emit(&edited, seal, bytes.len()),
        emit(&q, seal, bytes.len() - 1),
        emit(&q, &"0".repeat(64), bytes.len()),
    ] {
        assert!(!hold.status.success() && hold.stdout.is_empty());
    }
}

#[test]
fn segmented_commit_pins_counts_offsets_and_remainder_under_arbitrary_reads() {
    use std::io::{ErrorKind, Read};
    use wtn_zyme::book::{fused, post};
    struct Short<'a>(&'a [u8], usize, bool);
    impl Read for Short<'_> {
        fn read(&mut self, b: &mut [u8]) -> std::io::Result<usize> {
            self.2 = !self.2;
            if self.2 {
                return Err(ErrorKind::Interrupted.into());
            }
            let n = b.len().min(self.1);
            self.0.read(&mut b[..n])
        }
    }
    let pin = [0x35; 32];
    for n in [1usize, 1023, 1024, 1025, 2049, 65536] {
        let events = (0..n).map(|i| [2, i % 257, 0, i + 1]).collect::<Vec<_>>();
        let q = json!([
            64,
            104,
            hex::encode(pin),
            events,
            [[2], [2, 9], [0], [2]],
            0
        ]);
        let packet = fresh().prepare_commit(&q).unwrap();
        let tag: [u8; 32] = hex::decode(packet.header()[1][3].as_str().unwrap())
            .unwrap()
            .try_into()
            .unwrap();
        let bytes = packet.release(&tag, fused::MAX_BYTES).unwrap();
        let dir_size = bytes.len() - n * 8;
        let original = fused::Commit::open(&bytes, &pin, &tag).unwrap();
        for window in [7, 509, 8192] {
            let mut dir = Vec::new();
            let mut src =
                fused::Pending::start(Short(&bytes, window, false), &mut dir, &pin, &tag).unwrap();
            assert_eq!(src.count_words(), n);
            assert!((&mut src).eq(original.writes()));
            let map = src.verify_directory().unwrap();
            assert!(map.queries().eq(original.reads().queries()));
            assert_eq!(dir.len(), dir_size)
        }
        for cut in [
            0,
            fused::PREFIX - 1,
            fused::PREFIX,
            dir_size - 1,
            dir_size,
            bytes.len() - 1,
        ] {
            let mut buf = Vec::new();
            let fault = fused::Pending::start(&bytes[..cut], &mut buf, &pin, &tag)
                .and_then(|v| v.verify_directory())
                .err();
            assert_eq!(fault, Some((if cut < fused::PREFIX { 4 } else { 25 }, 0)));
        }
        let mut trailing = std::io::Cursor::new(bytes.repeat(2));
        let mut buf = Vec::new();
        let src = fused::Pending::start(&mut trailing, &mut buf, &pin, &tag).unwrap();
        assert_eq!(src.verify_directory().err(), Some((25, 0)));
        assert_eq!(trailing.position(), bytes.len() as u64 + 1);
        let mut bad = bytes.clone();
        bad[dir_size + 8 * (n - 1)..].fill(255);
        let mut src = fused::Pending::start(&bad[..], &mut buf, &pin, &tag).unwrap();
        let _ = src.next();
        assert_eq!(src.verify_directory().err(), Some((31, 0)));
        let seal = post::seal(104, &pin, &bad);
        let mut src = fused::Pending::start(&bad[..], &mut buf, &pin, &seal).unwrap();
        assert_eq!(src.nth(n - 1), Some(Err((27, n - 1))));
    }
}
