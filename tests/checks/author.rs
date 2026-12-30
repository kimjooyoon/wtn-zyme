#[test]
fn json_tool_requires_the_exact_program_and_read_set() {
    use sha2::{Digest, Sha256};
    use std::{fs, io::Write, process::Command, process::Stdio};
    let tmp = std::env::temp_dir().join(format!("zyme-author-{}", std::process::id()));
    fs::create_dir(&tmp).unwrap();
    struct Cleanup(std::path::PathBuf);
    impl Drop for Cleanup {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
    let _guard = Cleanup(tmp.clone());
    let git = Command::new("git")
        .args([
            "rev-parse",
            "--path-format=absolute",
            "--git-path",
            "objects",
        ])
        .output()
        .unwrap();
    assert!(git.status.success());
    assert!(
        Command::new("git")
            .current_dir(&tmp)
            .args(["init", "-q"])
            .status()
            .unwrap()
            .success()
    );
    fs::write(tmp.join(".git/objects/info/alternates"), git.stdout).unwrap();
    let cli = |args: &[&str], stdin: &[u8], ok: bool| {
        let mut child = Command::new(env!("CARGO_BIN_EXE_wtn-zyme"))
            .current_dir(&tmp)
            .arg("20")
            .args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        if !stdin.is_empty() {
            child.stdin.take().unwrap().write_all(stdin).unwrap();
        }
        let result = child.wait_with_output().unwrap();
        assert_eq!(
            result.status.success(),
            ok,
            "{args:?} {:?}",
            String::from_utf8_lossy(&result.stderr)
        );
        serde_json::from_slice::<Value>(&result.stdout).unwrap_or(Value::Null)
    };
    let file = "sample.json";
    let target = tmp.join(file);
    let code = tmp.join("ci/inputs/sample.json.z");
    let initial = cli(&["set", file, "", "object"], &[], true);
    assert!(initial[2][0][2].is_null());
    cli(&["set", file, "/a~1b", "array"], &[], true);
    let pin = cli(
        &["set", file, "/a~1b/-", "u64", "18446744073709551615"],
        &[],
        true,
    );
    let out = fs::read(&target).unwrap();
    let program = fs::read(&code).unwrap();
    assert_eq!(pin[4], hex::encode(Sha256::digest(&out)));
    assert_eq!(pin[1], hex::encode(Sha256::digest(&program)));
    assert_eq!(cli(&["check", file], &[], true), pin);
    assert_eq!(
        cli(&["steps", file], &[], true),
        json!([["set",[],{"a/b":[u64::MAX]}]])
    );
    let plan: Value = rmp_serde::from_slice(&program).unwrap();
    for i in 0..5 {
        let mut forged = plan.clone();
        match i {
            0 => forged[2] = json!([]),
            1 => forged[2]
                .as_array_mut()
                .unwrap()
                .push(json!([plan[2][0][0], "other.json", null])),
            2 => forged[1] = json!("other.json"),
            3 => forged[2][0][2] = json!("0".repeat(64)),
            _ => forged[4].as_array_mut().unwrap().push(plan[4][0].clone()),
        }
        fs::write(&code, rmp_serde::to_vec(&forged).unwrap()).unwrap();
        cli(&["check", file], &[], false);
    }
    fs::write(&code, &program).unwrap();
    let changed = serde_json::to_vec(&json!({"a/b":[0]})).unwrap();
    fs::write(&target, &changed).unwrap();
    let delta = cli(&["diff", file], &[], true);
    assert_eq!(delta, json!([false, [["set", ["a/b", 0], 0]]]));
    cli(&["check", file], &[], false);
    cli(&["format", file], &[], false);
    let mut forged = plan;
    forged[5] = json!(hex::encode(Sha256::digest(changed)));
    fs::write(&code, rmp_serde::to_vec(&forged).unwrap()).unwrap();
    cli(&["check", file], &[], false);
    fs::remove_file(&target).unwrap();
    fs::write(&code, &program).unwrap();
    cli(&["restore", file], &[], true);
    assert_eq!(fs::read(&target).unwrap(), out);
    fs::remove_file(&code).unwrap();
    cli(&["check", file], &[], false);
    cli(&["emit", "bad.json"], br#"{"a":0,"a":1}"#, false);
    for value in [
        "18446744073709551616",
        "18446744073709551617",
        "-9223372036854775809",
        "1e-999",
        "1.000000000000000001",
    ] {
        cli(&["emit", "bad.json"], value.as_bytes(), false);
    }
    assert!(!tmp.join("bad.json").exists());
    cli(
        &["emit", "bounds.json"],
        br#"[-9223372036854775808,18446744073709551615,0.500,5e-1,"18446744073709551617"]"#,
        true,
    );
    cli(&["set", "../outer.json", "", "object"], &[], false);
    std::os::unix::fs::symlink(&target, tmp.join("link.json")).unwrap();
    cli(&["set", "link.json", "", "object"], &[], false);
    let ordered = serde_json::to_vec(&json!({"z":[1,2],"q":{"r":true}})).unwrap();
    cli(&["rows", "ordered.json"], &ordered, true);
    cli(&["check", "ordered.json"], &[], true);
    let read = tmp.join("target/debug");
    fs::create_dir_all(&read).unwrap();
    let src = tmp.join("src");
    fs::create_dir(&src).unwrap();
    let deps = read.join("wtn-zyme.d");
    let tree = fs::canonicalize(&tmp).unwrap();
    let trace = |names: &[&str]| {
        let mut s = format!("{}/target/debug/wtn-zyme:", tree.display());
        for name in names {
            fs::write(src.join(name), []).unwrap();
            s.push_str(&format!(" {}/src/{name}", tree.display()));
        }
        fs::write(&deps, s).unwrap();
    };
    trace(&["main.rs", "lib.rs", "a.rs"]);
    let observed = cli(&["audit"], &[], false);
    cli(&["bind", "bad"], &[], false);
    cli(&["bind", observed["digest"].as_str().unwrap()], &[], true);
    assert_eq!(cli(&["audit"], &[], true)["count"], 3);
    let age = std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_000_000_000);
    let age_trace = |file: &std::path::Path| {
        fs::File::options()
            .write(true)
            .open(file)
            .unwrap()
            .set_modified(age)
            .unwrap()
    };
    let inputs = tmp.join("ci/reads.json");
    let proof = tmp.join("ci/inputs/ci/reads.json.z");
    let files = || [fs::read(&inputs).unwrap(), fs::read(&proof).unwrap()];
    let saved = files();
    age_trace(&deps);
    let stale = cli(&["audit"], &[], false);
    assert_eq!(stale["hold"], "stale_dep_info");
    assert_eq!(stale["source"], "target/debug/wtn-zyme.d");
    assert_eq!(
        stale["next"],
        json!([
            "cargo",
            "build",
            "--locked",
            "--bin",
            "wtn-zyme",
            "--example",
            "wtn-zyme-trial"
        ])
    );
    assert_eq!(stale["ok"], false);
    assert!(stale.get("digest").is_none());
    assert_eq!(
        cli(&["bind", observed["digest"].as_str().unwrap()], &[], false),
        stale
    );
    assert_eq!(saved, files());
    trace(&["main.rs", "lib.rs", "a.rs"]);
    assert_eq!(cli(&["audit"], &[], true)["count"], 3);
    fs::write(src.join("new.rs"), []).unwrap();
    let module = src.join("lib.rs");
    fs::write(&module, "mod new;").unwrap();
    let after = deps.metadata().unwrap().modified().unwrap() + std::time::Duration::from_secs(60);
    fs::File::options()
        .write(true)
        .open(&module)
        .unwrap()
        .set_modified(after)
        .unwrap();
    let added = cli(&["audit"], &[], false);
    assert_eq!(added["input"], "src/lib.rs");
    assert_eq!(added["hold"], "stale_dep_info");
    assert_eq!(files(), saved);
    trace(&["main.rs", "lib.rs", "b.rs"]);
    let mismatch = cli(&["audit"], &[], false);
    assert_eq!(mismatch["missing"], json!(["src/a.rs"]));
    assert_eq!(mismatch["extra"], json!(["src/b.rs"]));
    let entry = "examples/wtn-zyme-trial.rs";
    let policy = "ci/trial-reads.json";
    let grant = serde_json::to_vec(
        &json!({"source":"ci/reads.json","entry":entry,"exclude":["src/main.rs"]}),
    )
    .unwrap();
    let edge = cli(&["emit", policy], &grant, true);
    fs::create_dir(tmp.join("examples")).unwrap();
    fs::write(tmp.join(entry), []).unwrap();
    fs::create_dir(read.join("examples")).unwrap();
    let trial = read.join("examples/wtn-zyme-trial.d");
    let bind = |paths: &[&str]| {
        let prefix = tree.display().to_string().replace(' ', "\\ ");
        let mut body = format!(
            "{prefix}/target/debug/examples/wtn-zyme-trial: {prefix}/{entry} {prefix}/src/lib.rs"
        );
        for item in paths {
            body.push_str(&format!(" {prefix}/src/{item}"));
        }
        fs::write(&trial, body).unwrap();
    };
    bind(&["a.rs"]);
    let row = cli(&["audit", "trial"], &[], true);
    assert_eq!(row["projection"], json!([policy, edge[4], "trial"]));
    age_trace(&trial);
    let stale = cli(&["audit", "trial"], &[], false);
    assert_eq!(stale["source"], "target/debug/examples/wtn-zyme-trial.d");
    assert_eq!(stale["hold"], "stale_dep_info");
    assert!(stale.get("digest").is_none());
    bind(&["a.rs"]);
    assert_eq!(cli(&["audit", "trial"], &[], true), row);
    assert_eq!(row["count"], 3);
    for names in [&["a.rs", "main.rs"][..], &["b.rs"], &["a.rs", "a.rs"], &[]] {
        bind(names);
        cli(&["audit", "trial"], &[], false);
    }
    bind(&["a.rs"]);
    cli(&["audit", "bundle"], &[], false);
    let bundle = tmp.join("target/trial-build/release/examples/wtn-zyme-trial.d");
    fs::create_dir_all(bundle.parent().unwrap()).unwrap();
    let program = fs::read_to_string(&trial).unwrap().replace(
        "target/debug/examples/",
        "target/trial-build/release/examples/",
    );
    fs::write(&bundle, program).unwrap();
    let valid = cli(&["audit", "bundle"], &[], true);
    assert_eq!(valid["projection"][2], "bundle");
    age_trace(&bundle);
    let stale = cli(&["audit", "bundle"], &[], false);
    assert_eq!(stale["hold"], "stale_dep_info");
    assert_eq!(stale["next"], json!(["sh", "ci/trial-bundle.sh"]));
    cli(&["audit", "other"], &[], false);
    fs::write(tmp.join(policy), grant).unwrap();
    cli(&["audit", "trial"], &[], false);
}

#[test]
fn semantic_paths_distinguish_absence_null_and_array_insertion() {
    let left = json!({"a":null,"k":[2,4],"skip":true});
    let right = json!({"b":null,"k":[2,3,4],"skip":true});
    let delta = json!([
        ["del", ["a"]],
        ["set", ["b"], null],
        ["splice", ["k"], 1, 0, [3]]
    ]);
    assert_eq!(json!(wtn_zyme::author::diff(&left, &right).unwrap()), delta);
    let mut a = Agent::open(None).unwrap();
    let page = task(&mut a, json!(["run", "diff", [left, right]]));
    assert_eq!(page["data"], delta);
    assert_eq!(
        a.tool(&json!({"call":"find","args":["json_writer"],"remaining":4096}))["data"][0][0],
        525
    );
}
