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
