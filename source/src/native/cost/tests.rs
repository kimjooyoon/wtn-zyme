use super::*;

#[test]
fn child_exit_rss_and_timeout_are_independent() -> Result<()> {
    let mut process = Command::new("/bin/sh");
    process.args(["-c", "exit 19"]);
    let row = sample(&mut process, 2, Duration::from_secs(5))?;
    assert_eq!(row[3], 19);
    assert_eq!(row[4], false);
    assert!(row[1].as_u64().unwrap() > 0 && row[2].as_u64().unwrap() > 0);
    let mut slow = Command::new("/bin/sh");
    slow.args(["-c", "sleep 10 & wait"]);
    let t = Instant::now();
    let row = sample(&mut slow, 3, Duration::from_millis(100))?;
    assert!(t.elapsed() < Duration::from_secs(5));
    assert_eq!(row[3], 128 + libc::SIGKILL);
    assert_eq!(row[4], true);
    Ok(())
}

#[test]
fn bounds_and_rank_use_real_zyme() -> Result<()> {
    let mut data = json!([[], ["11"], null]);
    let job = json!([
        55,
        [[32, 201, 52428800], [64, 110, 104857600]],
        [[32, 200, 52428800], [64, 100, 10485760]]
    ]);
    data[2] = wtn_zyme::Agent::open(None).unwrap().request(&job).unwrap();
    delta(&data)?;
    for row in 0..4 {
        let mut corrupted = data.clone();
        corrupted[2][2][row][0][0] = json!(0);
        assert!(delta(&corrupted).is_err());
    }
    data[1][0] = json!("10");
    assert!(delta(&data).is_err());
    let trace = "[32,\"compile\",0,1,1024]\n[64,\"tests\",19,0,2048]\n";
    observations(trace)?;
    for bad in [
        trace.replace("19", "0"),
        trace.replace("2048", "0"),
        trace.replace("64", "32"),
        trace.repeat(2),
    ] {
        assert!(observations(&bad).is_err());
    }
    assert!(run("unchecked").is_err());
    assert_eq!(plan()[3].as_array().unwrap().len(), 12);
    Ok(())
}

#[test]
fn shared_queue_covers_each_runner_before_return() {
    let queue = include_str!("../../../../ci/queue.sh");
    let replay = include_str!("../../../../ci/replay.sh");
    let cost = include_str!("../../../../ci/test.sh");
    let route = "13 108 route";
    assert_eq!(queue.matches(route).count(), 1);
    assert!(queue.find(route).unwrap() < queue.find("exec cargo test").unwrap());
    assert_eq!(cost.matches("13 108 cost").count(), 1);
    for s in [queue, replay, cost] {
        assert!(!s.contains(ROUTE));
    }
    assert!(queue.contains("refs/heads/native/check") && queue.contains("sh ci/test.sh"));
    let source = include_str!("../../../Cargo.lock");
    let route = include_str!("../../../../ci/route/Cargo.lock");
    for package in route.split("[[package]]").skip(1) {
        if let Some((pin, _)) = package.split_once("checksum = ") {
            assert!(source.contains(pin), "{pin}");
        }
    }
}

#[test]
fn queue_trace_preserves_nested_failure_and_never_copies_arguments() -> Result<()> {
    let dir = std::env::temp_dir().join(format!("zyme-queue-trace-{}", std::process::id()));
    fs::create_dir(&dir)?;
    fs::write(
        dir.join("observe"),
        include_bytes!("../../../../ci/observe.sh"),
    )?;
    let run = |trace: bool| {
        let mut command = Command::new("sh");
        command
            .current_dir(&dir)
            .env_remove("ZYME_QUEUE_TRACE")
            .args([
                "observe",
                "164",
                "graph.pairs",
                "timing",
                "sh",
                "observe",
                "2",
                "bridge.meter",
                "timing",
                "sh",
                "-c",
                "exit 19",
                "sensitive",
            ]);
        if trace {
            command.env("ZYME_QUEUE_TRACE", "1");
        }
        command.output()
    };
    let plain = run(false)?;
    let file = dir.join("target/evidence/queue.jsonl");
    assert!(!file.exists());
    let nested = run(true)?;
    let progress = fs::read_to_string(file)?;
    let timing = fs::read_to_string(dir.join("timing"))?;
    fs::remove_dir_all(dir)?;
    for child in [&plain, &nested] {
        assert_eq!(child.status.code(), Some(19), "{child:?}");
        assert!(child.stdout.is_empty());
    }
    let decode = |lines: &str| {
        lines
            .lines()
            .map(serde_json::from_str::<Value>)
            .collect::<serde_json::Result<Vec<_>>>()
    };
    let rows = decode(&progress)?;
    let data = decode(&timing)?;
    assert_eq!(rows.len(), 4);
    assert_eq!(data.len(), 4);
    assert_eq!(rows[0], json!([164, "graph.pairs"]));
    assert_eq!(rows[1], json!([2, "bridge.meter"]));
    assert_eq!(&rows[2..], &data[2..]);
    for i in 2..4 {
        let row = rows[i].as_array().unwrap();
        assert_eq!(row.len(), 5);
        assert_eq!(&row[..2], rows[3 - i].as_array().unwrap());
        assert_eq!(row[2], 19);
        assert!(row[3].is_u64() && row[4].as_u64().unwrap() > 0);
    }
    Ok(())
}
