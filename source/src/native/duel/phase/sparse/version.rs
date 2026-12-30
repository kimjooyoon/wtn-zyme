use crate::{Result, Value, hash};
use std::cell::Cell;

const HOST: &str = "wtn-zyme/bridge/src/native/matched/phase.rs";
const PLAN: &str = "wtn-zyme/src/book/phase.rs";
const RENDER: &str = "wtn-zyme/src/book/phase/render.rs";
const PRIOR: &str = "308614fa90f6b3b53637f377beb648099d0c077e17e21709a5ace5ce2435781d";
const PIN: [(&str, &str); 3] = [
    (HOST, "9e17af446dc435c054767ac70a88c0096293b100"),
    (PLAN, "033893c7a5677283c31877151122f501ee111095"),
    (RENDER, "7028d2e7fb5030040d4e4dd4c3d41abdbf9ea32a"),
];

thread_local! {
    static ORDERED: Cell<bool> = const { Cell::new(false) };
}

pub(in crate::native::duel) fn replay<T>(
    graph: &Value,
    receipt: &Value,
    read: impl FnOnce() -> Result<T>,
) -> Result<T> {
    let files = &graph["files"];
    let witness = files.get(super::FILE);
    let proof = files.get(format!("wtn-zyme/{}", super::PROOF.0));
    let ordered = PIN.iter().all(|&(path, pin)| files[path][2] == pin);
    let sweep = receipt["raw"]["phase"].get(8).is_some();
    let present = |row: &Value| {
        row[2].as_str().is_some_and(|id| {
            matches!(id.len(), 40 | 64) && id.bytes().all(|b| b.is_ascii_hexdigit())
        })
    };
    let current = witness.is_some_and(present)
        && proof.is_some_and(present)
        && PIN.iter().all(|&(path, _)| present(&files[path]))
        && files[HOST][2] != PIN[0].1
        && files[PLAN][2] != PIN[1].1;
    if (witness.is_some() || proof.is_some()) && !current || sweep && !ordered && !current {
        return Err("phase_population_version".into());
    }
    struct Scope(bool);
    impl Drop for Scope {
        fn drop(&mut self) {
            ORDERED.set(self.0);
        }
    }
    let _scope = Scope(ORDERED.replace(ordered));
    read()
}

pub(in crate::native::duel::phase) fn bind(header: &mut Value) {
    if ORDERED.get() {
        header[2] = PRIOR.into();
    } else {
        let rows = header.as_array_mut().unwrap();
        for part in [
            include_bytes!("../../../../../../src/book/phase.rs").as_slice(),
            include_bytes!("../../../../../../src/book/phase/sparse.rs"),
            include_bytes!("../../../../../../bridge/Cargo.toml"),
            include_bytes!("../../../../../../bridge/sparse.toml"),
            include_bytes!("../../../../../../ci/ledger-pairs.sh"),
            super::PROOF.1,
        ] {
            rows.push(hash(part).into());
        }
    }
}

#[test]
fn archived_model_is_scoped_to_one_verified_source_tuple() {
    use super::super::reduce::header;
    use crate::json;
    let mut old = json!({"files":{}});
    for (path, id) in PIN {
        old["files"][path] = json!([1, 1, id]);
    }
    let mut current = old.clone();
    let model = format!("wtn-zyme/{}", super::PROOF.0);
    for path in [HOST, PLAN, super::FILE, &model] {
        current["files"][path] = json!([1, 1, "a".repeat(40)]);
    }
    let receipt = json!({"raw":{"phase":vec![0;9]}});
    let now = header();
    assert_eq!(now.as_array().unwrap().len(), 10);
    let result: Result<()> = replay(&old, &receipt, || {
        let earlier = header();
        assert_eq!(earlier.as_array().unwrap().len(), 4);
        assert_eq!(earlier[2], PRIOR);
        assert_ne!(earlier, now);
        assert_eq!(std::thread::spawn(header).join().unwrap(), now);
        assert_eq!(replay(&current, &receipt, || Ok(header()))?, now);
        assert_eq!(header(), earlier);
        Err("stop".into())
    });
    assert_eq!(result.unwrap_err().to_string(), "stop");
    assert_eq!(header(), now);
    for path in [HOST, PLAN, RENDER, super::FILE, &model] {
        let mut missing = current.clone();
        missing["files"].as_object_mut().unwrap().remove(path);
        assert!(replay(&missing, &receipt, || Ok(())).is_err());
    }
    for (path, _) in PIN {
        let mut mixed = old.clone();
        mixed["files"][path][2] = json!("b".repeat(40));
        assert!(replay(&mixed, &receipt, || Ok(())).is_err());
    }
    assert_eq!(header(), now);
}
