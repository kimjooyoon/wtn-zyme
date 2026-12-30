use super::{Result, Value, check, hash, header};

pub(crate) const FILE: &str = "wtn-zyme/source/src/native/duel/phase/sweep/ingest/decimal.rs";
const SCAN: &str = "wtn-zyme/src/book/phase/batch/snapshot/scan.rs";
const MODEL: &str = "wtn-zyme/proof/ledger/phase_decimal.smt2";
pub(crate) const PROOF: (&str, &[u8]) = (
    "proof/ledger/phase_decimal.smt2",
    include_bytes!("../../../../../../../proof/ledger/phase_decimal.smt2"),
);

const OLD: [(&str, &str, &str, usize); 2] = [
    (
        super::FILE,
        "48019e218c54596399c9ed8185d20ce6c3b1b3b9",
        "30bd6d7b0746ed8c82e72999ff808364227388a674ff796cd603a57a8dcc0c73",
        1,
    ),
    (
        SCAN,
        "4c5da1498568c6cbfee613f84a9aebbf2b534aee",
        "4aecd017b2d330da11076d8b695249c76b2b95525762d1d50d15107ca31c7a4c",
        3,
    ),
];

pub(super) fn archived() -> Value {
    let mut h = header();
    h.as_array_mut().unwrap().truncate(8);
    for (_, _, content, i) in OLD {
        h[i] = content.into();
    }
    h
}

pub(in crate::native::duel) fn version(files: &Value, record: Option<&Value>) -> Result<()> {
    let present = files.get(FILE).is_some();
    check(present == files.get(MODEL).is_some(), "decimal_model")?;
    let Some(row) = record else {
        return check(!present, "decimal_missing");
    };
    if !present {
        return check(
            OLD.iter().all(|&(path, oid, _, _)| files[path][2] == oid) && row[0] == archived(),
            "decimal_archive",
        );
    }
    let h = header();
    let valid =
        |key: &str, oid: &str, checksum: &Value| files[key][2] == oid || files[key][2] == *checksum;
    check(
        row[0] == h
            && valid(
                super::FILE,
                "a63dc8042bcfcb51a4e24686e253eb74a8406d46",
                &h[1],
            )
            && valid(SCAN, "95e4f2317928d9d4dd65639aca1c9e5d5aa457b9", &h[3])
            && valid(MODEL, "6e91b10c06d293f06ecf596e63a32ab0ea563bed", &h[8])
            && files[FILE][2].as_str().is_some_and(|s| {
                s.len() == 40 && s.bytes().all(|b| b.is_ascii_hexdigit())
                    || s == hash(include_bytes!("decimal.rs"))
            }),
        "decimal_version",
    )
}

pub(in crate::native) fn link(g: &mut crate::Graph) {
    if !g.data.files.contains(FILE) {
        return;
    }
    for id in [
        "wtn-zyme#phase_ingest",
        "wtn-zyme#wtn_phase_ingest",
        "wtn-zyme#phase_ingest_costs",
    ] {
        for path in [
            SCAN,
            super::FILE,
            FILE,
            "wtn-zyme/source/src/native/duel/phase/sparse/version.rs",
        ] {
            g.data.link(id, "src", path);
        }
        g.data.link(
            id,
            "test",
            "wtn-zyme/src/book/phase/batch/snapshot/tests.rs",
        );
        g.data.link(id, "test", SCAN);
        g.data.link(id, "checked_by", MODEL);
    }
}

#[cfg(test)]
pub(in crate::native::duel::phase) fn fixture(files: &mut Value) -> Value {
    for (path, id, _, _) in OLD {
        files[path] = crate::json!([0, 1, id]);
    }
    crate::json!([archived()])
}

#[test]
fn archived_and_current_parser_witnesses_cannot_be_exchanged() {
    use crate::json;
    let h = header();
    let mut old = json!({});
    let prior = fixture(&mut old);
    let mut now = json!({});
    for (path, i) in [(super::FILE, 1), (SCAN, 3), (MODEL, 8), (FILE, 9)] {
        now[path] = json!([1, 2, h[i]]);
    }
    for (files, correct, other) in [(old, prior[0].clone(), h.clone()), (now, h, archived())] {
        assert!(version(&files, Some(&json!([correct]))).is_ok());
        assert!(version(&files, Some(&json!([other]))).is_err());
        for key in [super::FILE, SCAN, MODEL, FILE] {
            let mut stale = files.clone();
            stale[key] = json!([1, 2, "0".repeat(64)]);
            assert!(version(&stale, Some(&json!([correct]))).is_err());
        }
    }
}
