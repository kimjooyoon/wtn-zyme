use super::{
    Channel, families, host, inputs,
    judge::sha,
    selected::{fixture, quote},
};
use serde_json::{Value, json};
use std::{
    env, fs,
    path::{Path, PathBuf},
};

pub(super) fn prepare(root: &Path, needs: &str, deals: &str) {
    fs::write(root.join("market.needs"), needs).unwrap();
    fs::write(root.join("market.deals"), deals).unwrap();
}

pub(super) fn unchanged(root: &Path, needs: &str, deals: &str) {
    assert_eq!(
        fs::read(root.join("market.needs")).unwrap(),
        needs.as_bytes()
    );
    assert_eq!(host::history(root), deals.as_bytes());
}

fn controls(exe: &[PathBuf; 2]) -> Value {
    let stage = host::Stage::new();
    let root = stage.dir("quote");
    let candidate = &exe[1];
    let reject = |input: &[u8]| {
        let out = host::pipe(&mut quote(candidate, &root, "-"), input);
        assert_eq!(out.status.code(), Some(2));
        assert!(out.stdout.is_empty() && out.stderr.is_empty());
    };
    reject(b"n\n");
    assert_eq!(fs::read_dir(&root).unwrap().count(), 0);
    let mut checks = Vec::new();
    for mode in 0..4 {
        let (catalog, data, ..) = inputs::fixture(mode);
        prepare(&root, &catalog, &data);
        let mut pair = Vec::new();
        for (name, stdin) in [("n", b"".as_slice()), ("-", b"n\nmissing\nn\n")] {
            let [a, b] = exe
                .each_ref()
                .map(|p| host::pipe(&mut quote(p, &root, name), stdin));
            assert_eq!(a.status.code(), Some(i32::from(name == "n" && mode >= 2)));
            assert_eq!(a.status, b.status);
            assert!(a.stderr.is_empty() && b.stderr.is_empty());
            host::check_bytes(&a.stdout, &b.stdout);
            let rows = host::lines(&a.stdout);
            assert_eq!(rows.len(), if name == "n" { 1 } else { 3 });
            assert_eq!(rows.first(), rows.last());
            if mode < 2 {
                assert_eq!(rows[0]["cost"], 10);
            } else {
                assert!(rows[0].to_string().contains(if mode == 2 {
                    "input_mismatch"
                } else {
                    "input_pending"
                }));
            }
            pair.push(json!([a.status.code(), a.stdout.len(), sha(&a.stdout)]));
        }
        unchanged(&root, &catalog, &data);
        checks.push(json!([mode, pair]));
    }
    for input in [
        b"".as_slice(),
        b"n\n\n",
        b"n\n#\n",
        b"n\nbuy n\n",
        b"n\n\xff",
        b"-\n",
        &[b'm'; 101],
        &b"n\n".repeat(257),
        &[b'0'; 25857],
    ] {
        reject(input);
    }
    let (needs, deals) = fixture(18, "z y", "");
    prepare(&root, &needs, &deals);
    for args in [
        ["buy", "n"],
        ["add", "day"],
        ["mcp", "-"],
        ["quote", "n\nm"],
    ] {
        let o = host::pipe(
            std::process::Command::new(candidate)
                .env_clear()
                .arg(&root)
                .args(args),
            &[],
        );
        assert_eq!(o.status.code(), Some(2));
        assert!(o.stdout.is_empty() && o.stderr.is_empty());
    }
    unchanged(&root, &needs, &deals);
    let (many, mut rich) = fixture(18, "z y", "");
    let need = format!("need {} by ann wants y z cost<=9\n", "n".repeat(100));
    let many = many + &need;
    rich.push_str("deposit ann 1\n");
    prepare(&root, &many, &rich);
    let wire = format!("{}\n", "n".repeat(100)).repeat(256);
    let [a, b] = exe
        .each_ref()
        .map(|p| host::run(&mut quote(p, &root, "-"), wire.as_bytes()));
    host::check_bytes(&a, &b);
    assert_eq!(host::lines(&a).len(), 256);
    unchanged(&root, &many, &rich);
    let seller = "s".repeat(90);
    let product = "p".repeat(90);
    let mut wide = String::new();
    let mut wants = String::new();
    for i in 1..=20 {
        wide.push_str(&format!(
            "product {product}{i} by {seller} gives x{i} cost=1\n"
        ));
        wants.push_str(&format!("x{i} "));
    }
    wide.push_str(&format!(
        "need {} by ann wants {wants}cost<=50\n",
        "n".repeat(100)
    ));
    let funded = format!("deposit ann 100\ndeposit {seller} 1000\n");
    prepare(&root, &wide, &funded);
    let one = host::run(&mut quote(&exe[0], &root, "-"), &wire.as_bytes()[..101]);
    let max = (1 << 20) / one.len();
    assert!((1..256).contains(&max));
    let full = host::run(
        &mut quote(candidate, &root, "-"),
        &wire.as_bytes()[..101 * max],
    );
    host::check_bytes(&full, &one.repeat(max));
    reject(&wire.as_bytes()[..101 * (max + 1)]);
    unchanged(&root, &wide, &funded);
    json!({"checks":checks,"refused":15,"limit":[wire.len(),a.len(),sha(&a)],"cap":[one.len(),max,sha(&full)]})
}

fn series(case: &str) -> (String, String, Vec<String>) {
    let (mut needs, deals) = if case == "cycle" {
        fixture(18, "y z", "takes z ")
    } else {
        fixture(18, "z y", "")
    };
    let width = match case {
        "pair" => 2,
        "repeat" => 8,
        "distinct" | "series" => 256,
        _ => return (needs, deals, vec!["n".to_owned()]),
    };
    for i in 0..256 {
        needs.push_str(&format!("need n{i} by ann wants z y cost<=9\n"));
    }
    (
        needs,
        deals,
        (0..256).map(|i| format!("n{}", (i * 31) % width)).collect(),
    )
}

fn compare(c: &mut Channel, exe: &[PathBuf; 2], binary: &Value, case: &str) -> Value {
    let stage = host::Stage::new();
    let (needs, deals, names) = series(case);
    let roots = ["a", "b"].map(|key| stage.dir(key));
    for root in &roots {
        prepare(root, &needs, &deals);
    }
    let revision = sha(&host::line(&json!([needs, deals])));
    let compact = case == "series";
    let req = if compact {
        let pair = families::probe(&exe[1], &roots[1], &needs, &deals);
        json!([65, 4, pair, ["n", 0, 31, 256, 256]])
    } else {
        json!([65, 3, revision, names])
    };
    let plan = c.call(&req);
    assert_eq!(plan[0], 65);
    let single = names.len() == 1;
    let arg = if single { "n" } else { "-" };
    let stdin = if single {
        Vec::new()
    } else {
        (names.join("\n") + "\n").into_bytes()
    };
    let frame = host::line(&req);
    let input = |i: usize| if compact && i == 1 { &frame } else { &stdin };
    let cmd = |i: usize| {
        if compact && i == 1 {
            super::selected::command(&exe[i], &roots[i], "65", "-")
        } else {
            quote(&exe[i], &roots[i], arg)
        }
    };
    let raw = [0, 1].map(|i| host::run(&mut cmd(i), input(i)));
    host::check_bytes(&raw[0], &raw[1]);
    let replies = host::lines(&raw[0]);
    assert_eq!(replies.len(), names.len());
    for (i, row) in replies.iter().enumerate() {
        assert_eq!(row["need"], names[i]);
        assert_eq!(row["cost"], if case == "cycle" { 9 } else { 6 });
        assert!(row["quote_id"].is_string());
        if !compact {
            let j = plan[4][i].as_u64().unwrap() as usize;
            assert_eq!(row, &replies[plan[3][j].as_u64().unwrap() as usize]);
        }
    }
    let mut windows = Vec::new();
    for pass in 0..2 {
        let mut samples = [[vec![], vec![]], [vec![], vec![]]];
        for k in 0..25 {
            let first = (k + pass) % 2;
            let rss = k >= 20;
            for i in [first, 1 - first] {
                let (out, x) = host::observe(&mut cmd(i), input(i), rss);
                host::check_bytes(&out, &raw[0]);
                samples[i][usize::from(rss)].push(x);
            }
        }
        windows.push(samples);
    }
    let outputs = host::digest(&[&raw[0], &raw[1]]);
    let mut scope = vec![
        req.clone(),
        plan[2].clone(),
        binary.clone(),
        outputs.clone(),
    ];
    if compact {
        assert_eq!(plan[4], json!([stdin.len(), frame.len()]));
        let (receipt, trace) = families::trace(c, &exe[1], &roots[1], &req, &raw[0]);
        assert_eq!(trace[3], json!([1, 255, 0, 0]));
        scope.push(receipt);
    }
    let decision = json!([67, 3, scope, windows]);
    let result = c.call(&decision);
    assert_eq!(result[0], 67);
    let chosen = result[2].as_u64().unwrap() as usize;
    let applied = host::run(&mut cmd(chosen), input(chosen));
    host::check_bytes(&raw[0], &applied);
    for root in &roots {
        unchanged(root, &needs, &deals);
    }
    json!({"case":case,"wire":[arg,stdin.len(),sha(&stdin)],"plan":plan,"decision":[decision,result],"applied":[chosen,applied.len(),sha(&applied)]})
}

pub(super) fn run(c: &mut Channel) -> Value {
    let exe =
        ["WTN_NEW", "ZYME_QUOTE"].map(|k| Path::new(&env::var(k).unwrap()).canonicalize().unwrap());
    let binary = Value::Array(
        exe.each_ref()
            .map(|p| {
                let b = fs::read(p).unwrap();
                json!([b.len(), sha(&b)])
            })
            .to_vec(),
    );
    let mut tests = controls(&exe);
    tests["families"] = families::controls(c, &exe);
    let rows = ["ready", "cycle", "pair", "repeat", "distinct", "series"]
        .map(|key| compare(c, &exe, &binary, key));
    assert_eq!(rows[4]["decision"][0][2][3], rows[5]["decision"][0][2][3]);
    json!({"v":2,"graph":[650,651,652,666,667,668],"binary":binary,"tests":tests,"rows":rows,
        "scope":"immutable_WTN_quote_process_warm_fs","samples":[2,20,5],
        "fields":["p50_ns","p95_ns","peak_rss_B","exe_B"],"dispatch":false,"retry":false})
}
