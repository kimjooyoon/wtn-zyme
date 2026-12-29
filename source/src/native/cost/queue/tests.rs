use super::*;
fn emit(bytes: &mut Vec<u8>, value: Value) {
    serde_json::to_writer(&mut *bytes, &value).unwrap();
    bytes.push(b'\n');
}

fn build(reuse: bool) -> Vec<u8> {
    let mut log = vec![];
    let mut stack = Vec::<u64>::new();
    for k in ORDER.into_iter().chain([0]) {
        if k == 6 && !reuse {
            continue;
        }
        let (tag, parent) = if k == 0 { ("", None) } else { spec(k).unwrap() };
        while stack.last().copied() != parent {
            let key = stack.pop().unwrap();
            let t = match key {
                161 => 400,
                164 => 350,
                5 => 260,
                _ => 5,
            };
            emit(
                &mut log,
                json!([
                    key,
                    spec(key).unwrap().0,
                    0,
                    t,
                    if key == 3 { 999 } else { 10 }
                ]),
            );
        }
        if k != 0 {
            stack.push(k);
            emit(&mut log, json!([k, tag]));
        }
    }
    log
}
#[test]
fn aggregate_is_nested_and_every_partial_line_or_lost_close_holds() {
    for reuse in [true, false] {
        let bytes = build(reuse);
        let report = read(&bytes[..], true).unwrap();
        let data = &report[3];
        assert_eq!(data["complete"], true);
        assert_eq!(data["peak_rss_B"], json!([3, 999]));
        assert_eq!(data["max_self_ms"], json!([5, 260]));
        assert_eq!(
            data["rows"].as_array().unwrap().len(),
            23 + usize::from(reuse)
        );
        for n in 0..bytes.len() {
            let cut = &bytes[..n];
            assert!(read(cut, true).is_err());
            if cut.is_empty() || cut.ends_with(b"\n") {
                assert_eq!(read(cut, false).unwrap()[3]["complete"], false);
            }
        }
        assert!(read(std::io::repeat(b'a'), false).is_err());
        assert!(read(bytes.repeat(2).as_slice(), false).is_err());
    }
}
#[test]
fn nested_failure_stays_bound_to_first_exit_and_never_echoes_input() {
    let bytes = build(false);
    let mut log = vec![];
    for raw in bytes.split_inclusive(|&b| b == 10) {
        let mut v = record(raw).unwrap();
        if v[0] == 3 && v.as_array().unwrap().len() == 5 {
            let now = read(&log[..], false).unwrap();
            assert_eq!(now[3]["open_inner_first"], json!([3, 164, 161]));
            for (i, bad) in [
                (0, json!(2)),
                (1, json!("private")),
                (2, json!(-1)),
                (3, json!("1")),
                (4, json!(0)),
            ] {
                let mut trial = log.clone();
                let mut changed = v.clone();
                changed[i] = bad;
                emit(&mut trial, changed);
                assert!(read(trial.as_slice(), false).is_err());
            }
            v[2] = json!(19);
            emit(&mut log, v);
            break;
        }
        emit(&mut log, v);
    }
    for k in [164, 161] {
        emit(&mut log, json!([k, spec(k).unwrap().0, 1, 68, 200]));
    }
    let report = read(&log[..], false).unwrap();
    assert_eq!(report[3]["failed"], json!([3, 19]));
    assert_eq!(report[3]["complete"], false);
    assert!(read(&log[..], true).is_err());
}

#[test]
fn trial_chain_is_required_before_the_expensive_graph_and_never_confuses_profiles() {
    let log = build(true);
    let filter = |omit: &[u64]| {
        log.split_inclusive(|&b| b == 10)
            .filter(|row| !omit.contains(&record(row).unwrap()[0].as_u64().unwrap()))
            .flatten()
            .copied()
            .collect::<Vec<_>>()
    };
    let main = filter(&[175]);
    for (bytes, branch) in [(&log, true), (&main, false)] {
        let verified = release(&bytes[..], branch).unwrap();
        assert_eq!(verified, read(&bytes[..], false).unwrap());
        assert!(release(&bytes[..], !branch).is_err());
        for (start, line) in bytes.split_inclusive(|&b| b == 10).enumerate() {
            if start % 2 == 0 && start < 14 {
                let tag = record(line).unwrap();
                let cut = bytes
                    .split_inclusive(|&b| b == 10)
                    .take(start + 1)
                    .flatten()
                    .copied()
                    .collect::<Vec<_>>();
                assert_eq!(
                    read(&cut[..], false).unwrap()[3]["open_inner_first"],
                    json!([tag[0]])
                );
                assert!(release(&cut[..], branch).is_err());
            }
        }
    }
    for key in 168..=177 {
        let lost = filter(&[key]);
        assert!(release(&lost[..], true).is_err());
        if key != 175 {
            assert!(release(&filter(&[175, key])[..], false).is_err());
        }
    }
    let legacy = filter(&(168..=177).collect::<Vec<_>>());
    assert!(read(&legacy[..], true).is_ok());
    assert!(release(&legacy[..], false).is_err());
    assert!(release(&legacy[..], true).is_err());
    let valid = filter(&[6, 175]);
    assert!(release(&valid[..], false).is_ok());
    let mut incomplete = vec![];
    emit(&mut incomplete, json!([168, "trial.audit"]));
    emit(&mut incomplete, json!([168, "trial.audit", 1, 6, 123]));
    let v = read(&incomplete[..], false).unwrap();
    assert_eq!(v[3]["failed"], json!([168, 1]));
    assert_eq!(v[3]["complete"], false);
}

#[test]
fn queue_script_executes_each_declared_trial_once_in_order() {
    let script = include_str!("../../../../../ci/queue.sh");
    let mut at = 0;
    for (index, label) in TRIAL.iter().enumerate() {
        let marker = format!("timed {} {label} ", index + 168);
        assert_eq!(script.matches(&marker).count(), 1);
        let offset = script.find(&marker).unwrap();
        assert!(offset > at);
        at = offset;
    }
    assert!(script.contains("policy=queue-main"));
    assert!(script.contains("policy=queue-branch"));
}
