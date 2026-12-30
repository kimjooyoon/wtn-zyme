include!("effects.rs");
include!("commit_stage.rs");
include!("commit_forecast.rs");
include!("forecast_reconcile.rs");
include!("forecast_chain.rs");
include!("forecast_replies.rs");
include!("commit_order.rs");
include!("observed_order.rs");

fn forecast_probe(
    op: &str,
    args: &[&str],
    input: &[u8],
    expected: &Result<Value, wtn_zyme::Fault>,
) {
    use std::{
        io::{ErrorKind, Write},
        process::{Command, Stdio},
    };
    let mut child = Command::new(env!("CARGO_BIN_EXE_wtn-zyme"))
        .args(["64", op])
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let sent = child.stdin.take().unwrap().write_all(input);
    let reply = child.wait_with_output().unwrap();
    match expected {
        Ok(value) => {
            sent.unwrap();
            assert!(reply.status.success() && reply.stderr.is_empty());
            assert!(reply.stdout.len() <= 256);
            assert_eq!(reply.stdout, format!("{value}\n").as_bytes());
        }
        Err((code, index)) => {
            assert_eq!(reply.status.code(), Some(1));
            assert!(reply.stdout.is_empty());
            assert_eq!(reply.stderr, format!("[{code},{index}]\n").as_bytes());
            if let Err(e) = sent {
                assert_eq!(e.kind(), ErrorKind::BrokenPipe);
            }
        }
    }
}

#[test]
fn agent_discovers_compiles_seals_and_resumes_the_exact_program() {
    let mut a = fresh();
    let plan = all(&mut a, json!(["show", "commit_window_program"]));
    let host = all(&mut a, json!(["show", plan[1]["host"]]));
    let cost = all(&mut a, json!(["show", host[2]["costs"]]));
    let abi: Value = serde_json::from_str(include_str!("../../../bridge/protocol.json")).unwrap();
    let spec = &abi["matched"]["event_program"];
    assert_eq!(host[0][2], "needs_bridge");
    assert_eq!(host[1]["compile"], plan[0][0]);
    assert_eq!(plan[1], spec["plan"]);
    assert_eq!(plan[3]["before_submit"], spec["save"]);
    assert_eq!(plan[4]["emit"], spec["emit"]);
    assert_eq!(host[1], spec["host"]);
    assert_eq!(host[2], spec["limits"]);
    assert_eq!(cost[1], spec["costs"]);
    assert_eq!(cost[2], spec["replay"]);
    assert!(abi["argv"].as_array().unwrap().contains(&host[1]["argv"]));
    let rec = all(&mut a, json!(["show", "event_recovery"]));
    assert_eq!(rec[1]["program"], json!([131, 1790]));
    let digest = &rec[2]["example"][3];
    let mut request = plan[2]["example"].clone();
    for (rows, n, dir) in [
        (request[6].clone(), 21, 16),
        (json!([[0, 8, 0, 1024]]), 1024, 8),
        (json!([[0, 1], [2, 3]].repeat(512)), 1024, 4096),
        (json!([[65535, 1, -65535, 2]]), 2, 8),
    ] {
        request[6] = rows;
        let info = a.request(&request).unwrap();
        let task=a.tool(&json!({"call":"task","args":["run",plan[3]["task"],&request.as_array().unwrap()[2..]],"tokens":512,"remaining":4096}));
        assert_eq!(task["data"], json!([info]));
        assert_eq!(info[2][5][0], 131);
        assert_eq!(info[2][5][1], n);
        assert_eq!(info[2][5][4], n * 384);
        assert!(info[3].is_null());
        assert_eq!(info[4], false);
        let seal: [u8; 32] = hex::decode(info[1][3].as_str().unwrap())
            .unwrap()
            .try_into()
            .unwrap();
        let len = info[2][4].as_u64().unwrap() as usize;
        assert!(
            a.prepare_commit(&request)
                .unwrap()
                .release(&seal, len - 1)
                .is_err()
        );
        let f = a
            .prepare_commit(&request)
            .unwrap()
            .release(&seal, len)
            .unwrap();
        assert_eq!(u16::from_le_bytes([f[2], f[3]]) as usize, dir);
        let mut wire = request.clone();
        wire[7] = json!(2 * len - 1);
        assert!(a.request(&wire).unwrap()[3].is_null());
        wire[7] = json!(2 * len);
        assert_eq!(a.request(&wire).unwrap()[3], hex::encode(&f));
        let restart = a
            .request(&json!([64, 129, 0, digest, request, 16384]))
            .unwrap();
        assert_eq!(restart[2][3][2][0][3], info[1][3]);
        assert_eq!(
            restart[3],
            a.request(&json!([64, 120, restart[2], [131, request[6]], 16384]))
                .unwrap()
        );
        assert_eq!(restart[4], info[2][2]);
        assert_eq!(restart[5], false);
        let p = hex::decode(restart[3][4].as_str().unwrap()).unwrap();
        assert_eq!(p[14], 131);
        assert_eq!(p[15..], f[4..4 + dir]);
        let mut other = request.clone();
        other[1] = json!(128);
        assert!(
            a.prepare_commit(&other)
                .unwrap()
                .release(&seal, 2 * len + 8192)
                .is_err()
        );
    }
}
