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
