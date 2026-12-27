use super::{
    tests::{ITEM, make},
    *,
};
use std::os::unix::fs::{PermissionsExt, symlink};

fn bytes(path: &Path) -> u64 {
    path.symlink_metadata().unwrap().blocks() * 512
}

fn artifact(path: &Path) -> u64 {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, [0x5a; 8192]).unwrap();
    bytes(path)
}

fn later() -> SystemTime {
    SystemTime::now() + Duration::from_secs(TTL + 5)
}

#[test]
fn fixed_rows_account_for_both_profiles_and_all_parts_while_hot() {
    let t = make("parts");
    let base = &t.0;
    let debug = base.join("target/debug");
    let release = base.join("target/release");
    let fingerprint = artifact(&debug.join(".fingerprint/one-0123456789abcdef/lib-one"));
    let build = artifact(&debug.join("build/two-0123456789abcdef/out/data"));
    let incremental = artifact(&debug.join("incremental/three-abcdefghijklm/nested/work"));
    let deps = bytes(&base.join(ITEM));
    let example = artifact(&debug.join("examples/four-0123456789abcdef"));
    let peer = artifact(&release.join("deps/libfive-fedcba9876543210.rmeta"));
    for name in LOCKS {
        File::create(release.join(name)).unwrap();
    }
    let kept = bytes(&debug.join("deps/keep"));
    let exe = bytes(&debug.join("wtn-zyme"));
    let unknown = artifact(&debug.join("deps/six-0123456789abcdef.ledger"));
    let other = artifact(&debug.join("custom/nested/file"));
    let generated = fingerprint + build + incremental + deps + example;
    assert!(generated > 0 && peer > 0);
    let hot = manage(base, 4, SystemTime::now()).unwrap();
    assert_eq!(hot.len(), 27);
    assert_eq!(hot[0], [21, 3600, 0]);
    assert_eq!(hot[1], [1, 12, generated + kept + unknown + exe + other]);
    assert_eq!(hot[2], [3, 0, 0]);
    assert_eq!(hot[3], [6, 5, exe + other]);
    for (i, size) in [fingerprint, build, incremental, deps, example]
        .into_iter()
        .enumerate()
    {
        assert_eq!(hot[4 + 2 * i], [1, 1, size]);
    }
    assert_eq!(hot[11], [6, 2, kept + unknown]);
    assert_eq!(hot[14], [1, 4, peer]);
    assert_eq!(hot[15], [3, 0, 0]);
    assert_eq!(hot[23], [1, 1, peer]);
    let now = later();
    let dry = manage(base, 0, now).unwrap();
    let report = manage(base, 4, now).unwrap();
    assert_eq!(report[1], [3, 12, hot[1][2]]);
    assert_eq!(report[2], [3, 5, generated]);
    assert_eq!(report[15], [3, 1, peer]);
    assert_eq!(dry, [report[0], report[2], report[15]]);
}

#[test]
fn one_recent_node_holds_the_whole_profile_until_exactly_one_hour() {
    let t = make("boundary");
    let base = &t.0;
    let debug = base.join("target/debug");
    let build = debug.join("build/example-abcdef0123456789/out/file");
    let total = artifact(&build) + bytes(&base.join(ITEM));
    let stamp = SystemTime::now() + Duration::from_secs(10);
    let limit = stamp + Duration::from_secs(TTL);
    let before = limit - Duration::from_nanos(1);
    File::open(debug.join("deps/keep"))
        .unwrap()
        .set_modified(limit)
        .unwrap();
    for path in [
        debug.clone(),
        debug.join(LOCKS[0]),
        debug.join(LOCKS[1]),
        debug.join(LOCKS[2]),
        debug.join("deps"),
        base.join(ITEM),
        debug.join("build"),
        debug.join("build/example-abcdef0123456789"),
        build.clone(),
    ] {
        let f = File::open(path).unwrap();
        f.set_modified(stamp).unwrap();
        let held = manage(base, 4, before).unwrap();
        assert_eq!(held[1][0], 1);
        assert_eq!(held[2], [3, 0, 0]);
        assert_eq!(held[6][2] + held[10][2], total);
        assert_eq!(manage(base, 0, before).unwrap()[1], [1, 0, 0]);
        let idle = manage(base, 4, limit).unwrap();
        assert_eq!(idle[2], [3, 2, total]);
        assert_eq!(idle[2], manage(base, 0, limit).unwrap()[1]);
        f.set_modified(stamp - Duration::from_secs(1)).unwrap();
    }
    File::open(build)
        .unwrap()
        .set_modified(limit + Duration::from_secs(1))
        .unwrap();
    let future = manage(base, 4, limit).unwrap();
    assert_eq!(future[1][0], 1);
    assert_eq!(future[6][0], 1);
    assert_eq!(future[10][0], 3);
    assert_eq!(future[2], [3, 0, 0]);
}

#[test]
fn busy_unsafe_and_missing_never_claim_eligible_bytes() {
    let t = make("busy");
    let base = &t.0;
    let debug = base.join("target/debug");
    let now = later();
    for name in LOCKS {
        let f = File::open(debug.join(name)).unwrap();
        f.try_lock().unwrap();
        let data = manage(base, 4, now).unwrap();
        assert_eq!(data[1], [2, 0, 0]);
        assert_eq!(data[2], [3, 0, 0]);
        assert_eq!(data[10], [2, 0, 0]);
        assert_eq!(data[14], [0, 0, 0]);
        assert!(data[1..].iter().all(|r| r[1..] == [0, 0]));
    }
    symlink(&debug, base.join("target/release")).unwrap();
    let outside = base.join("private");
    artifact(&outside.join("data"));
    symlink(&outside, debug.join("other")).unwrap();
    let safe = manage(base, 4, now).unwrap();
    assert_eq!(safe[14], [5, 0, 0]);
    assert_eq!(safe[3], [6, 4, bytes(&debug.join("wtn-zyme"))]);
    assert_eq!(safe[2], manage(base, 0, now).unwrap()[1]);
    let item = debug.join("build/item-fedcba9876543210");
    fs::create_dir_all(&item).unwrap();
    symlink(&outside, item.join("link")).unwrap();
    let unsafe_tree = manage(base, 4, now).unwrap();
    assert_eq!(unsafe_tree[1], [5, 0, 0]);
    assert_eq!(unsafe_tree[2], [3, 0, 0]);
    fs::remove_file(item.join("link")).unwrap();
    symlink(&outside, debug.join("examples")).unwrap();
    assert_eq!(manage(base, 4, now).unwrap()[1], [5, 0, 0]);
    assert!(outside.join("data").is_file());
}

#[test]
fn shared_and_sparse_files_do_not_inflate_allocated_bytes() {
    let t = make("shared");
    let base = &t.0;
    let debug = base.join("target/debug");
    fs::hard_link(base.join(ITEM), debug.join("shared")).unwrap();
    let sparse = debug.join("deps/libdisk-0123456789abcdef.rlib");
    File::create(&sparse).unwrap().set_len(1 << 20).unwrap();
    let now = later();
    let r = manage(base, 4, now).unwrap();
    assert_eq!(r[10], [3, 2, bytes(&sparse)]);
    assert_eq!(r[2], r[10]);
    assert_eq!(r[2], manage(base, 0, now).unwrap()[1]);
    assert_eq!(r[3], [6, 5, bytes(&debug.join("wtn-zyme"))]);
    assert_eq!(base.join(ITEM).metadata().unwrap().nlink(), 2);
}

#[test]
fn read_only_with_and_without_enrollment() {
    let t = make("readonly");
    let base = &t.0;
    let d = base.join("target/debug");
    let now = later();
    let stamp = base.join(STAMP);
    assert_eq!(manage(base, 4, now).unwrap()[0], [21, 3600, 0]);
    assert!(!stamp.exists());
    let identity = marker(&target(base, true).unwrap());
    fs::write(&stamp, &identity).unwrap();
    let mut paths = vec![
        base.join(ITEM),
        stamp.clone(),
        d.join("deps/keep"),
        d.join("wtn-zyme"),
    ];
    for name in LOCKS {
        let path = d.join(name);
        fs::set_permissions(&path, fs::Permissions::from_mode(0o400)).unwrap();
        paths.push(path);
    }
    let snapshot = || {
        paths
            .iter()
            .map(|p| {
                let m = p.symlink_metadata().unwrap();
                (
                    m.ino(),
                    m.mode(),
                    m.modified().unwrap(),
                    m.ctime(),
                    m.ctime_nsec(),
                    fs::read(p).unwrap(),
                )
            })
            .collect::<Vec<_>>()
    };
    let before = snapshot();
    let enrolled = manage(base, 4, now).unwrap();
    assert_eq!(enrolled[0], [21, 3600, 1]);
    assert_eq!(enrolled[2], [3, 1, bytes(&base.join(ITEM))]);
    assert_eq!(enrolled, manage(base, 4, now).unwrap());
    assert_eq!(before, snapshot());
    fs::write(&stamp, "wrong").unwrap();
    assert!(manage(base, 4, now).is_err());
    assert_eq!(fs::read_to_string(stamp).unwrap(), "wrong");
    assert!(manage(base, 5, now).is_err());
}

#[test]
fn controls_and_directories_must_be_trusted_before_inventory() {
    let t = make("controls");
    let base = &t.0;
    let d = base.join("target/debug");
    let now = later();
    let lock = d.join(LOCKS[2]);
    fs::remove_file(&lock).unwrap();
    assert_eq!(manage(base, 4, now).unwrap()[1], [5, 0, 0]);
    assert!(!lock.exists());
    fs::hard_link(base.join(ITEM), &lock).unwrap();
    assert_eq!(manage(base, 4, now).unwrap()[1], [5, 0, 0]);
    fs::remove_file(&lock).unwrap();
    symlink(base.join(ITEM), &lock).unwrap();
    assert_eq!(manage(base, 4, now).unwrap()[1], [5, 0, 0]);
    fs::remove_file(&lock).unwrap();
    File::create(lock).unwrap();
    fs::set_permissions(d.join("deps"), fs::Permissions::from_mode(0o777)).unwrap();
    assert_eq!(manage(base, 4, now).unwrap()[1], [5, 0, 0]);
    let tag = base.join("target/CACHEDIR.TAG");
    fs::rename(&tag, base.join("tag")).unwrap();
    symlink(base.join("tag"), &tag).unwrap();
    assert!(manage(base, 4, now).is_err());
    fs::remove_file(&tag).unwrap();
    fs::rename(base.join("tag"), &tag).unwrap();
    let alias = base.join("alias");
    symlink(base, &alias).unwrap();
    assert!(manage(&alias, 4, now).is_err());
    fs::rename(base.join("target"), base.join("moved")).unwrap();
    symlink(base.join("moved"), base.join("target")).unwrap();
    assert!(manage(base, 4, now).is_err());
}

#[test]
fn depth_guard_is_applied_even_to_recent_trees() {
    let t = make("depth");
    let base = &t.0;
    let path = base
        .join("target/debug/build/a-0123456789abcdef")
        .join("d/".repeat(47));
    fs::create_dir_all(&path).unwrap();
    assert_eq!(manage(base, 4, SystemTime::now()).unwrap()[1][0], 1);
    fs::write(path.join("too-deep"), "x").unwrap();
    let r = manage(base, 4, SystemTime::now()).unwrap();
    assert_eq!(r[1], [5, 0, 0]);
    assert_eq!(r[2], [3, 0, 0]);
}
