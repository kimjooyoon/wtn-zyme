use super::*;
use sha2::{Digest, Sha256};
use std::io::{self, ErrorKind, Read};

struct Short<'a>(&'a [u8], usize, bool);
impl Read for Short<'_> {
    fn read(&mut self, b: &mut [u8]) -> io::Result<usize> {
        self.2 = !self.2;
        if self.2 {
            return Err(ErrorKind::Interrupted.into());
        }
        let k = b.len().min(self.1);
        self.0.read(&mut b[..k])
    }
}
fn text(ranges: &[(usize, usize)]) -> Vec<u8> {
    let mut b = Vec::new();
    use io::Write;
    for &(start, width) in ranges {
        b.extend(b"phase_counts");
        for c in start..start + width {
            write!(b, " c{c}").unwrap()
        }
        b.push(10);
    }
    b
}

#[test]
fn snapshot_stream_fragmentation_approval_and_transport() {
    let pin = [0x75; 32];
    let mut seen = std::collections::BTreeSet::new();
    for rows in [
        vec![(0, 2), (9, 3), (99, 4), (998, 7), (9999, 2), (65535, 1)],
        vec![(0, 256), (1, 256), (2, 256), (3, 256)],
        vec![(65535, 1); 27],
        vec![(12, 3), (10, 3), (8, 3), (6, 3), (6, 1)],
    ] {
        let raw = text(&rows);
        let hash: [u8; 32] = Sha256::digest(&raw).into();
        let expected = runs::compile(&json!(hex::encode(pin)), &json!(rows), &json!(4096)).unwrap();
        seen.insert(expected[1].as_u64().unwrap());
        let visits = rows.iter().map(|r| r.1).sum::<usize>();
        for frag in 1..=19 {
            let f = || {
                compile(
                    &pin,
                    io::BufReader::with_capacity(frag, Short(&raw, frag, false)),
                    4096,
                )
                .unwrap()
            };
            let (mode, tag, frame) = f().release(&hash).unwrap();
            assert_eq!(expected[1], mode);
            assert_eq!(expected[4], tag);
            assert_eq!(expected[5], hex::encode(&frame));
            assert_eq!(
                f().receipt((frame.len() * 2) as u64),
                json!([
                    64,
                    OP,
                    [raw.len(), rows.len(), visits],
                    hex::encode(hash),
                    expected,
                    false
                ])
            );
            assert!(f().receipt((frame.len() * 2 - 1) as u64)[4][5].is_null());
            assert!(f().release(&[0; 32]).is_err());
        }
    }
    assert_eq!(seen.into_iter().collect::<Vec<_>>(), [126, 127, 130]);
}

#[test]
fn snapshot_ingest_exact_full_domain_and_limits() {
    let data = text(&[(0, 32768), (32768, 32768)]);
    let p = compile(&[7; 32], &data[..], 1).unwrap();
    assert_eq!(p.positions, 65536);
    assert_eq!(p.rows, 2);
    assert_eq!(p.size, data.len());
    let rows = text(&[(7, 1); 1024]);
    let packed = compile(&[0; 32], &rows[..], 1 << 20).unwrap().receipt(1024);
    assert_eq!(packed[4][3], 46);
    for bad in [
        text(&[(0, 32769)]),
        text(&[(0, 1); 1025]),
        text(&[(65535, 2)]),
    ] {
        assert!(compile(&[0; 32], &bad[..], 1).is_err())
    }
    assert!(compile(&[0; 32], &data[..], 0).is_err());
    assert!(compile(&[0; 32], &data[..], (1 << 20) + 1).is_err());
}
#[test]
fn snapshot_ingest_requires_a_complete_canonical_stream() {
    let one = b"phase_counts c0 c1 c2\n";
    for k in 0..one.len() {
        assert!(compile(&[0; 32], &one[..k], 1).is_err());
    }
    for k in 0..one.len() {
        let mut bad = one.to_vec();
        bad[k] = 0xff;
        assert!(compile(&[0; 32], bad.as_slice(), 1).is_err());
    }
    for raw in [
        "\n",
        "\0",
        "phases c1\n",
        "phase_counts c1\r\n",
        "phase_counts  c1\n",
        "phase_counts c1 \n",
        "phase_counts c3 c2\n",
        "phase_counts c12 c14\n",
        "phase_counts c1 c1\n",
        "phase_counts c-1\n",
        "phase_counts c01\n",
        "phase_counts C1\n",
        "phase_counts c\n",
        "phase_counts c4294967296\n",
        "phase_counts c65536\n",
        "phase_counts c3\np",
        "day\n",
    ] {
        let bytes = [one.as_slice(), raw.as_bytes()].concat();
        assert!(compile(&[0; 32], &bytes[..], 1).is_err(), "{raw:?}");
    }
}
#[test]
fn snapshot_inverse_rejects_valid_frames_for_different_sources() {
    let pin = [9; 32];
    let raw = scan::Scan::parse(&b"phase_counts c1 c2\nphase_counts c3\n"[..], &pin, 1024).unwrap();
    for (rev, src, n) in [
        (pin, json!([[1, 2], [3, 1]]), 1024),
        (pin, json!([[3, 1], [1, 2]]), 1024),
        (pin, json!([[1, 3]]), 1024),
        ([0; 32], json!([[1, 2], [3, 1]]), 1024),
        (pin, json!([[1, 2], [3, 1]]), 1023),
    ] {
        let q = runs::compile(&json!(hex::encode(rev)), &src, &json!(n)).unwrap();
        assert_eq!(
            check(&raw, &q).is_ok(),
            rev == pin && src == json!([[1, 2], [3, 1]]) && n == 1024
        );
    }
}

#[test]
fn decimal_chunks_preserve_frames_receipts_offsets_and_refusals() {
    use std::io::BufReader;
    let pin = [3; 32];
    let good = text(&[(89, 35), (985, 40), (9986, 58), (65490, 46)]);
    let compile_at = |x: &[u8], k| {
        compile(&pin, BufReader::with_capacity(k, Short(x, k, false)), 9999)
            .map(|c| c.receipt(8192))
    };
    let plain = compile_at(&good, 1).unwrap();
    assert_eq!(plain[2], json!([good.len(), 4, 179]));
    assert_eq!(plain[3], hex::encode(Sha256::digest(&good)));
    for k in 2..=good.len() {
        assert_eq!(compile_at(&good, k).unwrap(), plain);
    }
    for i in 0..good.len() {
        let mut x = good.clone();
        x[i] = 0xff;
        let slow = compile_at(&x, 1).unwrap_err();
        assert_eq!(compile_at(&x, 8192), Err(slow));
    }
    for (start, width, fault) in [
        (32768, 32768, None),
        (32767, 32769, Some(4)),
        (32769, 32768, Some(27)),
    ] {
        let src = text(&[(0, 7), (start, width)]);
        for chunk in [1, 71, 8192] {
            assert_eq!(compile_at(&src, chunk).err(), fault.map(|e| (e, 1)));
        }
    }
}
