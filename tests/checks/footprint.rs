fn footprint_fixture() -> Value {
    let mut rows = [[0u64; 3]; 27];
    rows[0] = [21, 3600, 1];
    for start in [1, 14] {
        rows[start + 1] = [3, 0, 0];
        for i in (2..13).step_by(2) {
            rows[start + i] = [6, 0, 0];
        }
    }
    rows[1] = [1, 8, 8192];
    rows[3] = [6, 4, 512];
    rows[8] = [1, 1, 1024];
    rows[10] = [3, 2, 6144];
    rows[11] = [6, 1, 512];
    rows[14] = [3, 6, 3072];
    rows[15] = [3, 2, 2048];
    rows[16] = [6, 4, 1024];
    rows[23] = [3, 2, 2048];
    json!([62, 16, rows])
}

#[test]
fn allocated_storage_does_not_imply_eligibility() {
    let mut a = Agent::open(None).unwrap();
    let mut req = footprint_fixture();
    assert_eq!(
        drive(&mut a, req.clone()),
        json!([
            62,
            16,
            1,
            [1, [8, 8192, 0, 0, [10, 6144]]],
            [3, [6, 3072, 2, 2048, [23, 2048]]],
            false
        ])
    );
    for state in [0, 2, 5, 6] {
        req[2][14] = json!([state, 0, 0]);
        req[2][15] = json!([3, 0, 0]);
        req[2][16] = json!([6, 0, 0]);
        for i in (17..27).step_by(2) {
            req[2][i] = json!([state, 0, 0]);
        }
        assert_eq!(drive(&mut a, req.clone())[4], json!([state, null]));
    }
}

#[test]
fn reject_partial_or_inconsistent_cache_scans() {
    let mut a = Agent::open(None).unwrap();
    for (i, row) in [
        (0, [21, 3599, 1]),
        (0, [21, 3600, 2]),
        (1, [3, 8, 8192]),
        (2, [3, 2, 6144]),
        (3, [6, 0, 512]),
        (10, [3, 2, 6145]),
        (11, [6, u64::MAX, 512]),
        (14, [2, 6, 3072]),
        (15, [3, 2, 512]),
        (16, [6, 4, u64::MAX - 511]),
        (23, [1, 2, 2048]),
        (24, [5, 0, 0]),
        (25, [3, 1, 0]),
    ] {
        let mut req = footprint_fixture();
        req[2][i] = json!(row);
        assert!(a.request(&req).is_err(), "{i}");
    }
    let mut req = footprint_fixture();
    req[2].as_array_mut().unwrap().pop();
    assert!(a.request(&req).is_err());
}

#[test]
fn visible_profiles_include_locks_and_count_directories_in_the_walk() {
    let mut a = Agent::open(None).unwrap();
    for start in [1, 14] {
        for count in 0..=3 {
            let mut req = footprint_fixture();
            let rows = &mut req[2];
            rows[start] = json!([3, count, 0]);
            rows[start + 1] = json!([3, 0, 0]);
            rows[start + 2] = json!([6, count, 0]);
            for part in (3..13).step_by(2) {
                rows[start + part] = json!([0, 0, 0]);
                rows[start + part + 1] = json!([6, 0, 0]);
            }
            assert_eq!(a.request(&req).is_ok(), count == 3);
            if count != 3 {
                continue;
            }
            for part in (3..13).step_by(2) {
                for extra in 0..=2 {
                    let mut case = req.clone();
                    let n = 262144 - 3 - extra;
                    case[2][start] = json!([3, n + 3, 0]);
                    case[2][start + 1] = json!([3, n, 0]);
                    case[2][start + part] = json!([3, n, 0]);
                    assert_eq!(a.request(&case).is_ok(), extra >= if part < 9 { 2 } else { 1 });
                }
            }
        }
    }
}
