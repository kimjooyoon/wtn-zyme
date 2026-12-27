use super::{R, Value, list, pin, plan, schema, txn};
use std::path::Path;

pub(super) fn verify(dir: &Path, expected: &str, revision: &str, receipt: &Value) -> R<()> {
    let [wire, ticket, payload, status, evidence] = list(receipt)? else {
        return Err((31, 0));
    };
    let [class, source, pins, _, _] = list(payload)? else {
        return Err((31, 0));
    };
    let suites = list(&schema()["classes"][0][2])?;
    if wire != 62
        || ticket != expected
        || status != "passed"
        || !evidence.is_null()
        || class != 1
        || source != revision
        || !pin(source, 40)
        || !matches!(pins.as_array().map(Vec::as_slice), Some([a, b]) if pin(a, 64) && pin(b, 64))
        || !(1..=128).contains(&suites.len())
    {
        return Err((31, 0));
    }
    let tickets = super::suite_tickets(suites, source, pins);
    let batch = plan(&tickets)?;
    if batch[1] != *ticket || batch[2] != *payload {
        return Err((31, 0));
    }
    txn(dir, |(sequence, pending, active, log, notes)| {
        if *sequence != suites.len() as u64 + 1
            || !pending.is_empty()
            || !active.is_null()
            || log.as_slice() != std::slice::from_ref(receipt)
            || !notes.is_empty()
        {
            return Err((31, 0));
        }
        Ok(())
    })
}

#[cfg(test)]
mod tests {
    use super::super::{State, hash};
    use super::*;
    use serde_json::json;
    use std::{fs, os::unix::fs::DirBuilderExt, path::PathBuf};

    const SHA: &str = "0123456789abcdef0123456789abcdef01234567";

    struct Queue(PathBuf);

    impl Queue {
        fn new(tag: &str) -> Self {
            let dir =
                std::env::temp_dir().join(format!("zyme-receipt-{tag}-{}", std::process::id()));
            fs::DirBuilder::new().mode(0o700).create(&dir).unwrap();
            Self(dir)
        }

        fn store(&self, state: State) {
            txn(&self.0, |current| {
                *current = state;
                Ok(())
            })
            .unwrap();
        }

        fn check(&self, receipt: &Value) -> R<()> {
            verify(&self.0, receipt[1].as_str().unwrap(), SHA, receipt)
        }
    }

    impl Drop for Queue {
        fn drop(&mut self) {
            fs::remove_dir_all(&self.0).unwrap();
        }
    }

    fn suites() -> &'static [Value] {
        list(&schema()["classes"][0][2]).unwrap()
    }

    fn passed() -> Value {
        let targets: Vec<_> = (0..suites().len()).collect();
        let mut order = targets.clone();
        order.sort_by_key(|&i| suites()[i] != "checks");
        let links: Vec<_> = order.iter().map(|&i| json!([i + 1, [i]])).collect();
        let payload = json!([1, SHA, ["a".repeat(64), "b".repeat(64)], targets, links]);
        json!([62, hash(&payload), payload, "passed", null])
    }

    fn completed(receipt: &Value) -> State {
        (
            suites().len() as u64 + 1,
            vec![],
            Value::Null,
            vec![receipt.clone()],
            vec![],
        )
    }

    #[test]
    fn only_the_exact_logged_worker_output_matches_the_requested_ticket_and_revision() {
        let dir = Queue::new("binding");
        let good = passed();
        let ticket = good[1].as_str().unwrap();
        dir.store(completed(&good));
        dir.check(&good).unwrap();
        assert!(verify(&dir.0, &"0".repeat(64), SHA, &good).is_err());
        assert!(verify(&dir.0, ticket, &"d".repeat(40), &good).is_err());

        let mut swapped = good.clone();
        swapped[2][2].as_array_mut().unwrap().swap(0, 1);
        dir.store(completed(&swapped));
        assert!(dir.check(&swapped).is_err());
        swapped[1] = json!(hash(&swapped[2]));
        dir.store(completed(&swapped));
        assert!(dir.check(&good).is_err());
        assert!(verify(&dir.0, ticket, SHA, &swapped).is_err());
        dir.check(&swapped).unwrap();
    }

    #[test]
    fn even_a_matching_hash_and_log_cannot_certify_a_different_workload() {
        let dir = Queue::new("payload");
        let good = passed();
        for (path, value) in [
            ("/0", json!(63)),
            ("/2/0", json!(2)),
            ("/2/1", json!("e".repeat(40))),
            ("/2/2", json!(["a".repeat(64)])),
            ("/2/2", json!(vec!["a".repeat(64); 3])),
            ("/2/2/0", json!("A".repeat(64))),
            ("/2/2/1", json!("b".repeat(63))),
            ("/2/3/0", json!(1)),
            ("/2/3", json!([0])),
            ("/2/4/0", good[2][4][1].clone()),
            ("/2/4/1/0", json!(0)),
            ("/2/4/1/1", json!([0, 1])),
            ("/2/4/1/1", json!([suites().len()])),
            ("/2/4", json!([])),
            ("/3", json!("failed")),
            ("/4", json!([])),
        ] {
            let mut altered = good.clone();
            *altered.pointer_mut(path).unwrap() = value;
            altered[1] = json!(hash(&altered[2]));
            dir.store(completed(&altered));
            assert!(dir.check(&altered).is_err(), "{path}");
        }
        let mut extra = good.clone();
        extra.as_array_mut().unwrap().push(Value::Null);
        dir.store(completed(&extra));
        assert!(dir.check(&extra).is_err());
        let mut reordered = good.clone();
        reordered[2][4].as_array_mut().unwrap().swap(0, 1);
        reordered[1] = json!(hash(&reordered[2]));
        dir.store(completed(&reordered));
        assert!(dir.check(&reordered).is_err());
    }

    #[test]
    fn a_fresh_run_has_no_other_activity_or_feedback() {
        let dir = Queue::new("state");
        let good = passed();
        assert!(dir.check(&good).is_err());
        for field in ["sequence", "pending", "active", "missing", "extra", "notes"] {
            let mut state = completed(&good);
            match field {
                "sequence" => state.0 += 1,
                "pending" => state.1.push(json!([state.0, 1, 1, SHA, good[2][2], [0]])),
                "active" => state.2 = json!([62, good[1], good[2]]),
                "missing" => state.3.clear(),
                "extra" => state.3.push(good.clone()),
                "notes" => state
                    .4
                    .push(json!([[1, good[1]], "duplicates", [2, good[1]]])),
                _ => unreachable!(),
            }
            dir.store(state);
            assert!(dir.check(&good).is_err(), "{field}");
        }
    }
}
