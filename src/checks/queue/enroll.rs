use super::{io, list, pin, plan, schema, txn};
use crate::R;
use serde_json::{Value, json};
use std::{collections::BTreeSet, fs, path::Path};

fn suites(tests: &Path, names: &[Value]) -> R<()> {
    if !tests.symlink_metadata().map_err(io)?.is_dir() {
        return Err((11, 0));
    }
    let mut missing = BTreeSet::new();
    for name in names {
        let name = name.as_str().ok_or((31, 0))?;
        if name.is_empty() || !missing.insert(format!("{name}.rs")) {
            return Err((31, 0));
        }
    }
    for entry in fs::read_dir(tests).map_err(io)? {
        let entry = entry.map_err(io)?;
        let kind = entry.file_type().map_err(io)?;
        if kind.is_symlink() {
            return Err((11, 0));
        }
        let name = entry.file_name();
        if name.as_encoded_bytes().ends_with(b".rs")
            && (!kind.is_file() || !missing.remove(name.to_str().ok_or((31, 0))?))
        {
            return Err((31, 0));
        }
    }
    if !missing.is_empty() {
        return Err((31, 0));
    }
    Ok(())
}

pub(super) fn enroll(dir: &Path, tests: &Path, revision: &str, lock: &str, env: &str) -> R<String> {
    if !pin(&json!(revision), 40) || !pin(&json!(lock), 64) || !pin(&json!(env), 64) {
        return Err((27, 0));
    }
    let names = list(&schema()["classes"][0][2])?;
    if !(1..=128).contains(&names.len()) {
        return Err((4, names.len()));
    }
    txn(dir, |(seq, pending, active, log, notes)| {
        if *seq != 1
            || !pending.is_empty()
            || !active.is_null()
            || !log.is_empty()
            || !notes.is_empty()
        {
            return Err((31, 0));
        }
        suites(tests, names)?;
        *pending = super::suite_tickets(names, &json!(revision), &json!([lock, env]));
        *seq += pending.len() as u64;
        let batch = plan(pending)?;
        let jobs = list(&batch[2][3])?;
        if jobs.len() != names.len()
            || jobs
                .iter()
                .enumerate()
                .any(|(i, job)| job.as_u64() != Some(i as u64))
            || list(&batch[2][4])?.len() != names.len()
        {
            return Err((31, 0));
        }
        batch[1].as_str().map(str::to_owned).ok_or((31, 0))
    })
}

#[cfg(test)]
mod tests {
    use super::super::{State, execute, query};
    use super::*;
    use std::{
        os::unix::fs::{DirBuilderExt, symlink},
        path::PathBuf,
        sync::Barrier,
        thread,
    };

    const REV: &str = "0123456789abcdef0123456789abcdef01234567";
    const LOCK: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
    const ENV: &str = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";

    struct Fixture {
        root: PathBuf,
        tests: PathBuf,
        queue: PathBuf,
    }

    fn declared() -> &'static [Value] {
        list(&schema()["classes"][0][2]).unwrap()
    }

    impl Fixture {
        fn new(label: &str) -> Self {
            let root =
                std::env::temp_dir().join(format!("zyme-enroll-{}-{label}", std::process::id()));
            fs::DirBuilder::new().mode(0o700).create(&root).unwrap();
            let tests = root.join("tests");
            fs::create_dir(&tests).unwrap();
            for suite in declared().iter().rev() {
                fs::File::create(tests.join(format!("{}.rs", suite.as_str().unwrap()))).unwrap();
            }
            let queue = root.join("state");
            Self { root, tests, queue }
        }

        fn submit(&self) -> R<String> {
            enroll(&self.queue, &self.tests, REV, LOCK, ENV)
        }

        fn state(&self) -> Vec<u8> {
            fs::read(self.queue.join("pending")).unwrap()
        }
    }

    impl Drop for Fixture {
        fn drop(&mut self) {
            fs::remove_dir_all(&self.root).unwrap();
        }
    }

    fn request(dir: &Path, args: Value) -> Vec<Value> {
        query(dir, args.as_array().unwrap()).unwrap()
    }

    #[test]
    fn enrollment_matches_sequential_puts_and_next_byte_for_byte() {
        let f = Fixture::new("sequential");
        let reference = f.root.join("old");
        fs::create_dir(f.tests.join("nested")).unwrap();
        fs::File::create(f.tests.join("nested/helper.rs")).unwrap();
        fs::File::create(f.tests.join("other.sh")).unwrap();
        for (i, name) in declared().iter().enumerate() {
            let p = if name == "checks" { 2 } else { 1 };
            let added = request(&reference, json!(["put", p, 1, REV, [LOCK, ENV], [i]]));
            assert_eq!(added[0][0], i + 1);
        }
        let next = request(&reference, json!(["next"]));
        let expected = fs::read(reference.join("pending")).unwrap();
        assert_eq!(next[0][1], f.submit().unwrap());
        assert_eq!(f.state(), expected);
        assert_eq!(request(&f.queue, json!(["next"])), next);
        let first = declared().iter().position(|n| n == "checks").unwrap();
        assert_eq!(next[0][2][4][0], json!([first + 1, [first]]));
        assert_eq!(f.submit(), Err((31, 0)));
        assert_eq!(f.state(), expected);
    }

    #[test]
    fn failed_inventory_does_not_publish_any_ticket() {
        let f = Fixture::new("inventory");
        let target = f.tests.join("checks.rs");
        let alternative = f.root.join("backup");
        fs::rename(&target, &alternative).unwrap();
        assert_eq!(f.submit(), Err((31, 0)));
        fs::create_dir(&target).unwrap();
        assert!(f.submit().is_err());
        fs::remove_dir(&target).unwrap();
        symlink(&alternative, &target).unwrap();
        assert_eq!(f.submit(), Err((11, 0)));
        fs::remove_file(&target).unwrap();
        fs::rename(&alternative, &target).unwrap();
        symlink(&f.tests, &alternative).unwrap();
        assert_eq!(enroll(&f.queue, &alternative, REV, LOCK, ENV), Err((11, 0)));
        let extra = f.tests.join("unknown.rs");
        fs::File::create(&extra).unwrap();
        assert_eq!(f.submit(), Err((31, 0)));
        assert!(f.state().is_empty());
        fs::remove_file(extra).unwrap();
        assert!(f.submit().is_ok());
    }

    #[test]
    fn invalid_pins_and_cancelled_sequence_cannot_be_reused() {
        let f = Fixture::new("stale");
        for (revision, lock, env) in [
            (&REV[1..], LOCK, ENV),
            (REV, &LOCK[..63], ENV),
            (REV, LOCK, &ENV[1..]),
            (&REV.to_uppercase(), LOCK, ENV),
            (REV, &LOCK.to_uppercase(), ENV),
            (REV, LOCK, &"g".repeat(64)),
        ] {
            assert!(enroll(&f.queue, &f.tests, revision, lock, env).is_err());
        }
        let old = "c".repeat(40);
        request(&f.queue, json!(["put", 1, 1, old, [LOCK, ENV], [0]]));
        request(&f.queue, json!(["cancel", 1]));
        let stale = f.state();
        assert_eq!(f.submit(), Err((31, 0)));
        assert_eq!(f.state(), stale);
    }

    #[test]
    fn stale_plan_cannot_claim_an_enrollment_with_different_pins() {
        let f = Fixture::new("pins");
        let current = f.submit().unwrap();
        let prior = f.state();
        let revision = "c".repeat(40);
        for (i, (head, lock, env)) in [(revision.as_str(), LOCK, ENV), (REV, ENV, LOCK)]
            .into_iter()
            .enumerate()
        {
            let dir = f.root.join(format!("stale-{i}"));
            let stale = enroll(&dir, &f.tests, head, lock, env).unwrap();
            assert_ne!(stale, current);
            let result = execute(&f.queue, &stale, |_, _| panic!("stale plan was accepted"));
            assert_eq!(result, Err((31, 0)));
            assert_eq!(f.state(), prior);
        }
    }

    #[test]
    fn existing_pending_active_history_or_feedback_is_preserved() {
        let f = Fixture::new("occupied");
        let ticket = json!([1, 1, 1, REV, [LOCK, ENV], [0]]);
        let batch = plan(std::slice::from_ref(&ticket)).unwrap();
        let states: [State; 4] = [
            (1, vec![ticket], Value::Null, vec![], vec![]),
            (1, vec![], batch.clone(), vec![], vec![]),
            (1, vec![], Value::Null, vec![batch], vec![]),
            (
                1,
                vec![],
                Value::Null,
                vec![],
                vec![json!([1, "duplicates", 2])],
            ),
        ];
        for (i, state) in states.into_iter().enumerate() {
            let dir = f.root.join(format!("occupied-{i}"));
            txn(&dir, |s| {
                *s = state;
                Ok(())
            })
            .unwrap();
            let path = dir.join("pending");
            let prior = fs::read(&path).unwrap();
            assert_eq!(enroll(&dir, &f.tests, REV, LOCK, ENV), Err((31, 0)));
            assert_eq!(fs::read(path).unwrap(), prior);
        }
    }

    #[test]
    fn concurrent_enrollment_has_one_winner_and_one_complete_batch() {
        let f = Fixture::new("race");
        let gate = Barrier::new(2);
        let submit = || {
            gate.wait();
            f.submit()
        };
        let (a, b) = thread::scope(|scope| {
            let other = scope.spawn(submit);
            (submit(), other.join().unwrap())
        });
        let winner = match (a, b) {
            (Ok(hash), Err((31, 0))) | (Err((31, 0)), Ok(hash)) => hash,
            result => panic!("unexpected enrollment outcomes: {result:?}"),
        };
        let state: State = serde_json::from_slice(&f.state()).unwrap();
        assert_eq!(state.0, declared().len() as u64 + 1);
        assert_eq!(state.1.len(), declared().len());
        assert!(state.2.is_null() && state.3.is_empty() && state.4.is_empty());
        assert_eq!(plan(&state.1).unwrap()[1], winner);
    }
}
