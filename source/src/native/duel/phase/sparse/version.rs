use super::super::ranges;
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
const REDUCE: &str = "wtn-zyme/src/book/phase/reduce.rs";
const OLD_REDUCE: &str = "5ad6eac0b8cb340cabd897e8148d66d12fcaeca04974e1453e8c6a5027c06c81";
const OLD_HOST: &str = "f0861cd48f7a3fee7d41ea08f105905fa78e84706ad79588cd3fe7927ce1f0c8";
const PAIRS: &str = "wtn-zyme/ci/ledger-pairs.sh";
const PAIRS_SOURCE: &[u8] = include_bytes!("../../../../../../ci/ledger-pairs.sh");
const PAIRS_BLOB: &str = "56290ee6aee355fab91706622054d0fc7a00edf6";
const ORIGINAL_BLOB: &str = "c095a3bbcf2dc7ccdfe675cbefe47b977191d619";
const ORIGINAL_PAIRS: &str = "77bf5653730653c7e50bb269e113f3fe95b25ae86fff3b1656fc34f217faed43";
const SPARSE: [(&str, &str); 6] = [
    (HOST, "692b61e1a9c8e3a625628a995f49388b1cf38670"),
    (PLAN, "8ffe259ec69d8306addef1c040a71871e58541fe"),
    PIN[2],
    (REDUCE, "934682f99e0d9bddd4dd07f9618d8ee9123e4192"),
    (super::FILE, "6b59fd055eb362c3c12f0eba082709d3f570034c"),
    (
        "wtn-zyme/proof/ledger/phase_sparse.smt2",
        "f31c33d546ab52bcffbee2ade245b6b6c8ba2b6c",
    ),
];

#[derive(Clone, Copy, PartialEq)]
enum Edition {
    Ordered,
    Sparse,
    OriginalRanges,
    Ranges,
}

thread_local! {
    static EDITION: Cell<Edition> = const { Cell::new(Edition::Ranges) };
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
    let ext = [ranges::FILE, ranges::KERNEL, ranges::MODEL];
    let added = receipt["raw"]["phase"].get(19).is_some();
    let script = files[PAIRS][2].as_str();
    let original = matches!(script, Some(ORIGINAL_BLOB | ORIGINAL_PAIRS));
    let edition = if added {
        if !current
            || !ext.iter().all(|path| files.get(*path).is_some_and(present))
            || !present(&files[REDUCE])
            || files[REDUCE][2] == SPARSE[3].1
            || files[HOST][2] == SPARSE[0].1
        {
            return Err("phase_ranges_version".into());
        }
        if original {
            Edition::OriginalRanges
        } else if script == Some(PAIRS_BLOB) || files[PAIRS][2] == hash(PAIRS_SOURCE) {
            Edition::Ranges
        } else {
            return Err("phase_pairs_version".into());
        }
    } else if ext.iter().any(|path| files.get(*path).is_some()) {
        return Err("phase_ranges_missing".into());
    } else if current {
        if !original || !SPARSE.iter().all(|&(path, pin)| files[path][2] == pin) {
            return Err("phase_sparse_tuple".into());
        }
        Edition::Sparse
    } else {
        Edition::Ordered
    };
    struct Scope(Edition);
    impl Drop for Scope {
        fn drop(&mut self) {
            EDITION.set(self.0);
        }
    }
    let _scope = Scope(EDITION.replace(edition));
    super::super::sweep::ingest::decimal::version(files, receipt["raw"]["phase"].get(16))?;
    read()
}

pub(in crate::native::duel::phase) fn bind(header: &mut Value) {
    let edition = EDITION.get();
    if matches!(edition, Edition::Ordered | Edition::Sparse) {
        header[1] = OLD_REDUCE.into();
    }
    if edition == Edition::Ordered {
        header[2] = PRIOR.into();
    } else {
        if edition == Edition::Sparse {
            header[2] = OLD_HOST.into();
        }
        let rows = header.as_array_mut().unwrap();
        for part in [
            include_bytes!("../../../../../../src/book/phase.rs").as_slice(),
            include_bytes!("../../../../../../src/book/phase/sparse.rs"),
            include_bytes!("../../../../../../bridge/Cargo.toml"),
            include_bytes!("../../../../../../bridge/sparse.toml"),
        ] {
            rows.push(hash(part).into());
        }
        rows.push(if edition == Edition::Ranges {
            hash(PAIRS_SOURCE).into()
        } else {
            ORIGINAL_PAIRS.into()
        });
        rows.push(hash(super::PROOF.1).into());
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
    current["files"][PAIRS] = json!([1, PAIRS_SOURCE.len(), PAIRS_BLOB]);
    let model = format!("wtn-zyme/{}", super::PROOF.0);
    for path in [
        HOST,
        PLAN,
        super::FILE,
        &model,
        REDUCE,
        ranges::FILE,
        ranges::KERNEL,
        ranges::MODEL,
    ] {
        current["files"][path] = json!([1, 1, "a".repeat(40)]);
    }
    let receipt = json!({"raw":{"phase":vec![0;9]}});
    let mut extended = json!({"raw":{"phase":vec![0;20]}});
    extended["raw"]["phase"][16] =
        super::super::sweep::ingest::decimal::fixture(&mut current["files"]);
    let now = header();
    assert_eq!(now.as_array().unwrap().len(), 10);
    assert_eq!(now[8], hash(PAIRS_SOURCE));
    for script in [ORIGINAL_BLOB, ORIGINAL_PAIRS] {
        let mut v = current.clone();
        v["files"][PAIRS][2] = script.into();
        let mut prior = now.clone();
        prior[8] = ORIGINAL_PAIRS.into();
        assert_ne!(prior, now);
        let mut archived = extended.clone();
        let previous = EDITION.replace(Edition::OriginalRanges);
        archived["raw"]["phase"][16] =
            super::super::sweep::ingest::decimal::fixture(&mut v["files"]);
        EDITION.set(previous);
        assert!(replay(&v, &extended, || Ok(())).is_err());
        assert!(replay(&current, &archived, || Ok(())).is_err());
        assert_eq!(replay(&v, &archived, || Ok(header())).unwrap(), prior);
        assert_eq!(header(), now);
    }
    let mut unknown = current.clone();
    unknown["files"][PAIRS][2] = json!("c".repeat(40));
    assert!(replay(&unknown, &extended, || Ok(())).is_err());
    let result: Result<()> = replay(&old, &receipt, || {
        let earlier = header();
        assert_eq!(earlier.as_array().unwrap().len(), 4);
        assert_eq!(earlier[2], PRIOR);
        assert_ne!(earlier, now);
        assert_eq!(std::thread::spawn(header).join().unwrap(), now);
        assert_eq!(replay(&current, &extended, || Ok(header()))?, now);
        let mut wrong = extended.clone();
        wrong["raw"]["phase"][16] = json!([[]]);
        assert!(replay(&current, &wrong, || Ok(())).is_err());
        assert_eq!(header(), earlier);
        Err("stop".into())
    });
    assert_eq!(result.unwrap_err().to_string(), "stop");
    assert_eq!(header(), now);
    let mut prior = json!({"files":{}});
    prior["files"][PAIRS] = json!([76, 3253, ORIGINAL_BLOB]);
    for (path, pin) in SPARSE {
        prior["files"][path] = json!([1, 1, pin]);
    }
    let archive = replay(&prior, &receipt, || Ok(header())).unwrap();
    assert_eq!(archive[1], OLD_REDUCE);
    assert_eq!(archive[2], OLD_HOST);
    assert_ne!(archive, now);
    assert!(replay(&prior, &extended, || Ok(())).is_err());
    assert!(replay(&current, &receipt, || Ok(())).is_err());
    for path in [
        PAIRS,
        HOST,
        PLAN,
        RENDER,
        super::FILE,
        &model,
        REDUCE,
        ranges::KERNEL,
        ranges::MODEL,
        ranges::FILE,
    ] {
        let mut missing = current.clone();
        missing["files"].as_object_mut().unwrap().remove(path);
        assert!(replay(&missing, &extended, || Ok(())).is_err());
    }
    for (path, _) in SPARSE {
        let mut mixed = prior.clone();
        mixed["files"][path][2] = json!("b".repeat(40));
        assert!(replay(&mixed, &receipt, || Ok(())).is_err());
    }
    for (path, _) in PIN {
        let mut mixed = old.clone();
        mixed["files"][path][2] = json!("b".repeat(40));
        assert!(replay(&mixed, &receipt, || Ok(())).is_err());
    }
    assert_eq!(header(), now);
}
