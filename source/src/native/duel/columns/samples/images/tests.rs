use super::*;
use crate::{Result, native::duel::launch};
use std::{
    fs,
    os::unix::fs::{PermissionsExt, symlink},
    process::Command,
};

fn raw() -> Value {
    let pins = std::array::from_fn::<_, 7, _>(|i| hex::encode([i as u8; 32]));
    let mut events = vec![Value::Null; 11];
    events.push(json!([0, pins[5]]));
    events.push(json!([0, pins[6]]));
    json!({
        "scale":[[[],null,["original",[[0,1,pins[0],pins[1]]]]]],
        "meter":[0,pins[2]],
        "bins":[pins[3],pins[4]],
        "columns":[0,0,0,0,0,[pins[5]]],
        "phase":[0,0,0,events]
    })
}

#[test]
fn binary_inputs_must_be_complete_and_heap_must_be_shared() {
    let baseline = raw();
    let stamp = capture(&baseline).unwrap();
    assert!(stamp.iter().enumerate().all(|(i, v)| v == &[i as u8; 32]));
    for path in PATHS.into_iter().chain([
        "/phase/3/11/1",
        "/scale/0/2/1/0/2",
        "/scale/0/2/1/0/3",
        "/scale/0/2/0",
    ]) {
        let mut v = baseline.clone();
        *v.pointer_mut(path).unwrap() = Value::Null;
        assert!(capture(&v).is_none(), "{path}");
    }
    let mut v = baseline;
    v["phase"][3][11][1] = json!("df".repeat(32));
    assert!(capture(&v).is_none());
    assert!(Compared::between(&Index::default(), &Index::default()).is_none());
}

#[test]
fn every_image_subset_has_exact_vetoes() {
    let index = Index {
        3: capture(&raw()),
        ..Default::default()
    };
    for mask in 0..128 {
        let mut b = Index {
            3: index.3.clone(),
            ..Default::default()
        };
        for (i, bytes) in b.3.as_mut().unwrap().iter_mut().enumerate() {
            if mask & (1 << i) != 0 {
                bytes[31] ^= 1;
            }
        }
        let cmp = Compared::between(&index, &b).unwrap();
        assert_eq!(
            cmp.rows()[0][1].as_array().unwrap().len(),
            (mask as u8).count_ones() as usize
        );
        for (table, name, n) in [
            ("resident", "id", 3),
            ("trial", REVIEW_ID, 4),
            ("trial", FLIGHT_IDS[1], 4),
            ("trial", CLOSE_IDS[0], 4),
            ("ledger", "replay_cover", 4),
            ("ledger", "event_commit", 5),
            ("ledger", "event_history", 5),
            ("ledger", "batch_126", 5),
            ("ledger", "batch_127", 5),
            ("ledger", "batch_130", 5),
            ("ledger", "batch_138", 5),
            ("ledger", "event_stage", 6),
            ("ledger", "event_session", 7),
        ] {
            let required = index.inputs(table, name).unwrap();
            assert_eq!(required.names().collect::<Vec<_>>(), ROLES[..n]);
            let changed = (0..n).any(|i| index.3.as_ref().unwrap()[i] != b.3.as_ref().unwrap()[i]);
            assert_eq!(cmp.veto(required).is_some(), changed, "{name}/{mask}");
        }
        for row in cmp.rows() {
            assert!(row.to_string().len() <= 150)
        }
    }
    assert!(index.inputs("ledger", "event_none").is_none());
    assert!(index.inputs("other", "event_commit").is_none());
}

#[test]
fn runner_root_exclusive_and_stable_across_branches_only() -> Result<()> {
    let root = launch::fresh(b"")?;
    let stage = root.0.join("zyme-source.measured");
    let create = |branch: &str, event: &str| {
        Command::new("sh")
            .arg(concat!(env!("CARGO_MANIFEST_DIR"), "/../ci/pair-root.sh"))
            .env_clear()
            .env("PATH", "/usr/bin:/bin")
            .env("RUNNER_TEMP", &root.0)
            .env("GITHUB_ACTIONS", "true")
            .env("GITHUB_REPOSITORY", "kimjooyoon/wtn-zyme")
            .env("GITHUB_EVENT_NAME", event)
            .env("GITHUB_REF", format!("refs/heads/{branch}"))
            .output()
    };
    for branch in ["native/check", "main"] {
        let got = create(branch, "push")?;
        assert!(got.status.success());
        assert_eq!(got.stdout, format!("{}\n", stage.display()).as_bytes());
        assert_eq!(fs::metadata(&stage)?.permissions().mode() & 0o777, 0o700);
        fs::write(stage.join("owned"), b"hold")?;
        let busy = create("main", "push")?;
        assert!(!busy.status.success() && busy.stdout.is_empty());
        assert_eq!(fs::read(stage.join("owned"))?, b"hold");
        fs::remove_file(stage.join("owned"))?;
        fs::remove_dir(&stage)?;
    }
    symlink(&root.0, &stage)?;
    assert!(!create("native/check", "push")?.status.success());
    fs::remove_file(&stage)?;
    let a = create("experiment", "push")?;
    let b = create("main", "pull_request")?;
    assert!(a.status.success() && b.status.success());
    assert_ne!(a.stdout, b.stdout);
    assert!(!stage.exists());
    Ok(())
}
