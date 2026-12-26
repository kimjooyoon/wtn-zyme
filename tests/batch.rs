use serde_json::json;
use std::{
    io::Write,
    process::{Command, Stdio},
};
use wtn_zyme::{Agent, compile};

#[test]
fn all_operations_all_widths() {
    for op in 32..=46 {
        let mut src = vec![10, 0, 10, 1];
        match op {
            41 | 42 | 46 => src.extend([35, 10, 0, 10, 1, 40]),
            45 => src.extend([35, 10, 0]),
            _ => (),
        }
        src.extend([
            op,
            if matches!(op, 35 | 40..=42 | 46) {
                54
            } else {
                48
            },
            10,
            1,
            48,
        ]);
        let p = compile(&src).unwrap();
        let mut k = p.kernel().unwrap();
        for len in [0, 1, 63, 64, 65, 129, 1024] {
            let mut inputs = vec![];
            let mut expected = vec![];
            for i in 1..=len as u64 {
                let x = i + 10;
                let y = i % 11 + 1;
                inputs.extend([x, y]);
                let result = p.eval_with(&[x, y], &[]).unwrap();
                expected.extend([
                    result[0][1]
                        .as_u64()
                        .unwrap_or_else(|| u64::from(result[0][1].as_bool().unwrap())),
                    y,
                ]);
            }
            let mut out = vec![0; len * 2];
            k.batch(&inputs, &mut out).unwrap();
            assert_eq!(out, expected);
        }
        assert_eq!(k.batch(&[1], &mut []), Err((25, 1)));
    }
}

#[test]
fn earliest_failure_and_partial_output() {
    let src = [10, 0, 10, 1, 32, 48, 10, 0, 10, 1, 38, 48];
    let p = compile(&src).unwrap();
    let mut k = p.kernel().unwrap();
    let mut rows = vec![[42, 2]; 128];
    rows[100] = [u64::MAX, 1];
    rows[90] = [1, 0];
    let mut out = vec![0; 256];
    assert_eq!(k.batch(rows.as_flattened(), &mut out), Err((7, 90)));
    assert_eq!(&out[..180], [44, 21].repeat(90));
    assert!(out[180..].iter().all(|x| *x == 0));
    let mut agent = Agent::open(None).unwrap();
    agent.request(&json!([0, src])).unwrap();
    let mut frames = json!(rows);
    frames[91] = json!([1]);
    assert_eq!(agent.request(&json!([9, 1, frames])), Err((7, 90)));
    frames[89] = json!([false, 1]);
    assert_eq!(agent.request(&json!([9, 1, frames])), Err((25, 89)));
    let path = std::env::temp_dir().join(format!("zyme-batch-{}.z", std::process::id()));
    let mut file = std::fs::File::create_new(&path).unwrap();
    file.write_all(&src).unwrap();
    drop(file);
    let mut child = Command::new(env!("CARGO_BIN_EXE_wtn-zyme"))
        .arg("2")
        .arg(&path)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let bytes = rows
        .as_flattened()
        .iter()
        .flat_map(|v| v.to_le_bytes())
        .collect::<Vec<_>>();
    child.stdin.take().unwrap().write_all(&bytes).unwrap();
    let result = child.wait_with_output().unwrap();
    std::fs::remove_file(path).unwrap();
    assert!(!result.status.success());
    assert_eq!(result.stderr, b"[7,90]\n");
    assert_eq!(
        result.stdout,
        out[..180]
            .iter()
            .flat_map(|x| x.to_le_bytes())
            .collect::<Vec<_>>()
    );
}

#[test]
fn sparse_zero_and_constants() {
    let src = [10, 255, 1, 255, 255, 255, 255, 255, 255, 255, 255, 44, 48];
    let p = compile(&src).unwrap();
    let mut k = p.kernel().unwrap();
    let mut out = [0; 65];
    k.batch(&[8; 65 * 256], &mut out).unwrap();
    assert_eq!(out, [u64::MAX - 8; 65]);
    let mut a = Agent::open(None).unwrap();
    a.request(&json!([0, [135, 48]])).unwrap();
    assert_eq!(
        a.request(&json!([9, 1, [[], []]])).unwrap(),
        json!([9, 1, [[7], [7]]])
    );
}

#[test]
fn neon_checked_lanes_preserve_prefixes_and_aliasing_roots() {
    for (src, cols) in [
        (&[10, 1, 10, 0, 32, 4, 48, 48][..], 2),
        (&[10, 1, 10, 0, 33, 4, 48, 48][..], 2),
        (&[10, 0, 131, 32, 48][..], 1),
    ] {
        let p = compile(src).unwrap();
        let mut k = p.kernel().unwrap();
        let sub = src.contains(&33);
        let valid = if cols == 1 { vec![7] } else { vec![3, 7] };
        let invalid = if cols == 1 {
            vec![u64::MAX - 2]
        } else if sub {
            vec![8, 7]
        } else {
            vec![1, u64::MAX]
        };
        let value = if sub { 4 } else { 10 };
        for n in [1, 7, 8, 9, 15, 16, 17, 63, 64, 65, 128, 137] {
            for at in 0..=n {
                let mut inputs = vec![999];
                inputs.extend(valid.repeat(n));
                if at < n {
                    inputs[1 + at * cols..1 + (at + 1) * cols].copy_from_slice(&invalid);
                }
                let mut dst = vec![777; n * cols + 2];
                let out = &mut dst[1..=n * cols];
                let result = k.batch(&inputs[1..], out);
                assert_eq!(result, if at < n { Err((7, at)) } else { Ok(()) });
                assert!(out[..at * cols].iter().all(|&x| x == value));
                assert!(out[at * cols..].iter().all(|&x| x == 777));
                assert_eq!(dst[0], 777);
                assert_eq!(dst[n * cols + 1], 777);
            }
        }
    }
}

#[test]
fn neon_wide_inputs_match_the_reference_on_full_words() {
    let mut seed = 918267u64;
    let mut next = || {
        seed = seed
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        seed
    };
    for op in [32, 33] {
        let p = compile(&[10, 1, 10, 0, op, 48, 10, 1, 48]).unwrap();
        let mut k = p.kernel().unwrap();
        let mut xs = vec![0; 514];
        let mut expected = xs.clone();
        for _ in 0..64 {
            for (row, out) in xs
                .as_chunks_mut::<2>()
                .0
                .iter_mut()
                .zip(expected.as_chunks_mut::<2>().0)
            {
                let (x, y) = (next(), next());
                let a = x.max(y);
                let b = if op == 32 {
                    y.min(u64::MAX - a)
                } else {
                    x.min(y)
                };
                *row = [b, a];
                *out = [if op == 32 { a + b } else { a - b }, a];
            }
            let mut out = vec![0; 514];
            k.batch(&xs, &mut out).unwrap();
            assert_eq!(out, expected);
        }
    }
}
