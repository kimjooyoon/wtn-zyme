use super::*;

fn packets(profile: &Value, count: usize, indexed: bool) -> Vec<u8> {
    let mut out = line(
        &json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-11-25"}}),
    );
    out.extend(line(
        &json!({"jsonrpc":"2.0","method":"notifications/initialized"}),
    ));
    for i in 0..count {
        let mask = (i + 3) % 4;
        let args = if indexed {
            json!(["claim", mask])
        } else {
            json!(["run", "claim_prefer", [mask, profile[6]]])
        };
        out.extend(line(&json!({"jsonrpc":"2.0","id":2+i,"method":"tools/call",
            "params":{"name":"zyme","arguments":{"call":"task","args":args,"remaining":4096,"tokens":192}}})));
    }
    out
}

fn series(root: &Path, profile: &Value, digest: &str, count: usize) -> Value {
    let inputs = [false, true].map(|b| packets(profile, count, b));
    let execute = |side: usize, rss: bool| {
        let mut cmd = zyme();
        cmd.args(["17", "0"])
            .env_clear()
            .env("HOME", root)
            .current_dir(root);
        if side == 1 {
            cmd.args(["741", digest, "profile"]);
        }
        observe(&mut cmd, &inputs[side], rss)
    };
    let expected = execute(0, false).0;
    let replies = lines(&expected);
    assert_eq!(replies.len(), count + 1);
    for (i, row) in replies[1..].iter().enumerate() {
        assert_eq!(row["id"], 2 + i);
        assert_eq!(row["result"]["isError"], false);
        let answer = decode(
            row["result"]["content"][0]["text"]
                .as_str()
                .unwrap()
                .as_bytes(),
        );
        assert_eq!(answer["data"], json!([profile[7][(i + 3) % 4][0]]));
    }
    assert_eq!(execute(1, false).0, expected);
    let mut windows = Vec::new();
    for pass in 0..2 {
        let mut samples = [[vec![], vec![]], [vec![], vec![]]];
        for i in 0..25 {
            let rss = i >= 20;
            let first = (pass + i) % 2;
            for side in [first, 1 - first] {
                let (response, value) = execute(side, rss);
                assert_eq!(response, expected);
                samples[side][usize::from(rss)].push(value);
            }
        }
        windows.push(samples);
    }
    json!({"count":count,"wire":inputs.map(|x|x.len()),"answer":[expected.len(),sha(&expected)],"windows":windows})
}

pub(crate) fn measure(file: &str) -> Value {
    let stage = Stage::new();
    let root = stage.dir("binding");
    let raw = fs::read(file).unwrap();
    let profile = decode(&raw);
    let digest = sha(&raw);
    fs::write(root.join("profile"), &raw).unwrap();
    let rows = [1, 64].map(|n| series(&root, &profile, &digest, n));
    json!({"v":1,"source":profile[2],"host":profile[4],"binding":[raw.len(),digest],
        "scope":"same_zyme_stdio_cold_process_warm_files_includes_profile_load","samples":[2,20,5],
        "rows":rows,"dispatch":false,"retry":false})
}
