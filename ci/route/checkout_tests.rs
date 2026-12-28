use super::*;

#[test]
fn retry_is_transport_only_and_never_exceeds_two_reads() {
    use Fetch::*;
    let row = native(PEERS, false).unwrap()[0];
    for first in [Ready, Rejected, Deadline, Network] {
        for next in [Ready, Rejected, Deadline, Network] {
            let mut calls = [first, next].into_iter();
            let mut sleeps = 0;
            let ok = fetch(row, || calls.next().unwrap(), || sleeps += 1);
            let retry = matches!(first, Deadline | Network);
            assert_eq!(sleeps, usize::from(retry));
            assert_eq!(calls.len(), usize::from(!retry));
            assert_eq!(ok, first == Ready || (retry && next == Ready));
        }
    }
}

#[test]
fn observed_unavailability_is_distinct_from_a_refused_or_invalid_pin() {
    for (message, expected) in [
        (
            "Failed to connect to github.com port 443 after 134582 ms: Couldn't connect to server",
            true,
        ),
        ("The requested URL returned error: 503", true),
        ("Could not resolve host: github.com", true),
        ("The requested URL returned error: 403", false),
        ("The requested URL returned error: 404", false),
        ("SSL certificate problem", false),
        ("Could not resolve host: github.com\nfatal: invalid", false),
    ] {
        let err = format!(
            "fatal: unable to access 'https://github.com/kimjooyoon/needs.git/': {message}\n"
        );
        assert_eq!(transient(err.as_bytes()), expected);
    }
    assert!(!transient(b"fatal: remote error: upload-pack: not our ref"));
    assert!(!transient(
        b"remote: Failed to connect to github.com port 443"
    ));
}

#[test]
fn stalled_transport_is_killed_and_a_fatal_error_is_not_a_timeout() {
    let now = Instant::now();
    let mut slow = Command::new("/bin/sh");
    slow.args(["-c", "sleep 5 & wait"]);
    assert_eq!(
        attempt(&mut slow, Duration::from_millis(60)),
        Fetch::Deadline
    );
    assert!(now.elapsed() < Duration::from_secs(4));
    let mut fail = Command::new("/bin/sh");
    fail.args(["-c", "printf 'fatal: refused' >&2; exit 128"]);
    assert_eq!(attempt(&mut fail, BUDGET), Fetch::Rejected);
    let mut err = Command::new("/bin/sh");
    err.args(["-c", "printf \"fatal: unable to access 'https://github.com/kimjooyoon/wtn.git/': Could not resolve host: github.com\\n\" >&2; exit 128"]);
    assert_eq!(attempt(&mut err, BUDGET), Fetch::Network);
}

#[test]
fn graph_alias_and_native_pins_are_distinct_and_total() {
    let n = native(PEERS, false).unwrap();
    assert_eq!(n.iter().map(|r| r[0]).collect::<Vec<_>>(), SOURCES);
    assert_eq!(native(PEERS, true).unwrap(), &n[2..]);
    let g = pins(GRAPH).unwrap();
    assert!(g.iter().any(|r| r[0] == "wtn-scale" && r[1] == "wtn"));
    let rev = n[0][2];
    assert!(exact(format!("{rev}\n").as_bytes(), rev));
    assert!(!exact(format!("{rev}\n{rev}\n").as_bytes(), rev));
    assert!(!exact(b"wrong\n", rev));
    for bad in [
        json!([]),
        json!([n[0], n[0]]),
        json!([[".", "wtn", rev]]),
        json!([["wtn", "../wtn", rev]]),
        json!([["wtn", "wtn", "HEAD"]]),
        json!([["wtn", "wtn", "0".repeat(40)]]),
    ] {
        assert!(pins(&serde_json::to_vec(&bad).unwrap()).is_none());
    }
    assert!(native(&serde_json::to_vec(&n[1..]).unwrap(), false).is_none());
    let mut changed = n.clone();
    changed[0][1] = "needs";
    assert!(native(&serde_json::to_vec(&changed).unwrap(), false).is_none());
}

#[test]
fn interrupted_fetch_leaves_no_lock_for_the_next_attempt() {
    let root = env::temp_dir().join(format!("zyme-interrupted-{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    let pin = native(PEERS, false).unwrap()[0];
    let mut count = 0;
    assert!(fetch(
        pin,
        || fresh(&root, |stage| {
            count += 1;
            let lock = stage.join(".git/shallow.lock");
            assert!(!lock.exists());
            if count == 1 {
                fs::write(lock, "stale").unwrap();
                Fetch::Deadline
            } else {
                Fetch::Ready
            }
        }),
        || {}
    ));
    assert_eq!(count, 2);
    assert!(!root.join(".incoming").exists());
    assert!(root.join(".git/HEAD").is_file());
    assert!(!root.join(".git/shallow.lock").exists());
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn an_existing_target_refuses_the_whole_set_before_fetch() {
    let root = env::temp_dir().join(format!("zyme-checkout-{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    fs::create_dir(root.join("lines")).unwrap();
    assert!(!batch("sources", &root, &native(PEERS, false).unwrap()));
    assert!(!root.join("wtn").exists());
    let graph_rows = pins(GRAPH).unwrap();
    let data = graph_rows
        .iter()
        .map(|r| r.join("\t") + "\n")
        .collect::<String>();
    let list = root.join("pins");
    fs::write(&list, &data).unwrap();
    assert_eq!(graph(&root).unwrap(), graph_rows);
    fs::write(&list, data.replace(graph_rows[0][2], "HEAD")).unwrap();
    assert!(graph(&root).is_none());
    fs::remove_file(list).unwrap();
    fs::remove_dir(root.join("lines")).unwrap();
    fs::remove_dir(root).unwrap();
}

#[test]
fn local_git_replay_materializes_only_the_exact_fetched_commit() {
    let base = env::temp_dir().join(format!("zyme-peer-test-{}", std::process::id()));
    fs::create_dir(&base).unwrap();
    let repo = base.join("repo");
    fs::create_dir(&repo).unwrap();
    assert!(run(&repo, &["init", "-q", "--template="]));
    fs::write(repo.join("unit"), b"one").unwrap();
    assert!(run(&repo, &["add", "--", "unit"]));
    let tree = git(&repo).arg("write-tree").output().unwrap();
    assert!(tree.status.success());
    let head = git(&repo)
        .args([
            "-c",
            "user.name=zyme",
            "-c",
            "user.email=zyme@example.invalid",
            "-c",
            "commit.gpgsign=false",
            "commit-tree",
            std::str::from_utf8(&tree.stdout).unwrap().trim(),
            "-m",
            "unit",
        ])
        .output()
        .unwrap();
    assert!(head.status.success());
    let rev = std::str::from_utf8(&head.stdout).unwrap().trim();
    assert!(span::revision(rev));
    assert!(run(&repo, &["update-ref", "HEAD", rev]));
    let copy = |dir: &Path| {
        let mut cmd = git(dir);
        cmd.env("GIT_ALLOW_PROTOCOL", "file")
            .args(["fetch", "-q", "--no-tags", "--depth=1"])
            .arg(&repo)
            .arg(rev);
        attempt(&mut cmd, BUDGET)
    };
    let pin = ["native", "wtn", rev];
    let target = base.join(pin[0]);
    assert!(materialize(&target, pin, false, copy));
    assert_eq!(fs::read(target.join("unit")).unwrap(), b"one");
    assert!(batch("verify", &base, &[pin]));
    fs::write(target.join("unit"), b"two").unwrap();
    assert!(!batch("verify", &base, &[pin]));
    assert!(!materialize(&target, pin, false, |_| panic!()));
    assert_eq!(fs::read(target.join("unit")).unwrap(), b"two");
    let graph = base.join("graph");
    assert!(materialize(&graph, ["graph", "wtn", rev], true, copy));
    assert!(!graph.join("unit").exists());
    assert!(at(&graph, "HEAD^{commit}", rev));
    let bad = base.join("mismatch");
    let mut calls = 0;
    let other = [
        "mismatch",
        "wtn",
        "11223344556677889900aabbccddeeff00112233",
    ];
    assert!(!materialize(&bad, other, false, |dir| {
        calls += 1;
        let r = copy(dir);
        assert_eq!(r, Fetch::Ready);
        r
    }));
    assert_eq!(calls, 1);
    assert!(!bad.join("unit").exists());
    assert!(!bad.join(".git").exists());
    fs::remove_dir_all(base).unwrap();
}
