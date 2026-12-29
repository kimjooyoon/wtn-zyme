use super::*;
use crate::native::matched::check::Scratch;
use sha2::{Digest, Sha256};

fn digest(input: &[u8]) -> String {
    hex::encode(Sha256::digest(input))
}
fn invoke(root: &Path, grant: &[String], raw: &[u8]) -> R<Vec<u8>> {
    let mut out = vec![];
    match Host::phase_sweep("138", root, grant, raw, &mut out) {
        Ok(()) => Ok(out),
        Err(e) => {
            assert!(out.is_empty());
            Err(e)
        }
    }
}

#[test]
fn snapshot_sealed_source_matches_index_and_settled_ledger() {
    for body in [
        "deposit a0 100\noffer c5 a0 20\noffer c11 a0 20\ncancel c11 a0\n",
        "deposit a0 100\ndeposit a1 80\noffer c5 a0 20\nclaim c5 a1\nday\n",
    ] {
        let dir = Scratch::new();
        let file = dir.0.join("market.deals");
        fs::write(&file, body).unwrap();
        let text=b"phase_counts c4 c5 c6\nphase_counts c11\nphase_counts c10\nphase_counts c9\nphase_counts c8\nphase_counts c4 c5 c6\n";
        let args = vec![
            digest(body.as_bytes()),
            digest(text),
            "4".into(),
            "11".into(),
            "10".into(),
            "4096".into(),
        ];
        let actual = invoke(&dir.0, &args, text).unwrap();
        let mut out = vec![];
        let rev = revision(&args[0]).unwrap();
        let (op, tag, data) = batch::snapshot::compile(&rev, &text[..], 4096)
            .unwrap()
            .release(&revision(&args[1]).unwrap())
            .unwrap();
        let mut grant = args[1..].to_vec();
        grant[0] = tag;
        Host::phase_sweep(&op.to_string(), &dir.0, &grant, &data[..], &mut out).unwrap();
        assert_eq!(actual, out);
        assert_eq!(actual.iter().filter(|b| **b == 10).count(), 6);
        let mut limited = args.clone();
        limited[5] = actual.len().to_string();
        assert_eq!(invoke(&dir.0, &limited, text).unwrap(), actual);
        limited[5] = (actual.len() - 1).to_string();
        assert_eq!(invoke(&dir.0, &limited, text).unwrap_err().0, 4);
        for (i, v, why) in [
            (0, "00".repeat(32), 19),
            (1, "00".repeat(32), 31),
            (2, "5".into(), 18),
            (3, "10".into(), 18),
            (4, "9".into(), 18),
            (5, "01024".into(), 27),
            (0, args[0].to_uppercase(), 27),
            (1, args[1].to_uppercase(), 27),
        ] {
            let mut bad = args.clone();
            bad[i] = v;
            assert_eq!(invoke(&dir.0, &bad, text).unwrap_err().0, why);
        }
        let mut edited = text.to_vec();
        let pos = text.windows(4).position(|s| s == b" c10").unwrap();
        edited[pos + 3] = b'1';
        assert_eq!(invoke(&dir.0, &args, &edited).unwrap_err().0, 31);
        assert_eq!(fs::read(&file).unwrap(), body.as_bytes());
        fs::write(&file, format!("{body}day\n")).unwrap();
        assert_eq!(invoke(&dir.0, &args, text).unwrap_err().0, 19)
    }
}

#[test]
fn snapshot_no_access_before_complete_parse_and_approval() {
    let dir = Scratch::new();
    let text = b"phase_counts c0\n";
    let mut args = vec![
        "01".repeat(32),
        "00".repeat(32),
        "0".into(),
        "22".into(),
        "1024".into(),
        "100".into(),
    ];
    assert_eq!(invoke(&dir.0, &args, text).unwrap_err().0, 31);
    for invalid in [
        b"day\n".as_slice(),
        b"phase_counts c1 c0\n",
        b"phase_counts c1\x00\n",
        b"phase_counts c1",
    ] {
        let bytes = [text.as_slice(), invalid].concat();
        args[1] = digest(&bytes);
        assert_eq!(invoke(&dir.0, &args, &bytes).unwrap_err().0, 27);
    }
    assert!(fs::read_dir(&dir.0).unwrap().next().is_none())
}
