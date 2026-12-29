use super::*;
use std::{
    fmt::Write,
    io::{self, BufReader},
};

fn text(mask: u8, ids: &[u16]) -> String {
    let mut out = String::new();
    for (i, word) in QUERIES.iter().enumerate() {
        if mask & (1 << i) != 0 {
            out.push_str(word);
            for id in ids {
                write!(out, " c{id}").unwrap()
            }
            out.push('\n')
        }
    }
    out
}

fn round(mask: u8, src: &[u16], code: u8) {
    let pin = [5; 32];
    let msg = text(mask, src);
    let raw = msg.as_bytes();
    let a = compile(&pin, raw).unwrap();
    let q = a.receipt(u64::MAX);
    assert_eq!(
        q[2],
        json!([raw.len(), mask, src.len() * mask.count_ones() as usize])
    );
    assert_eq!(q[3], hex::encode(Sha256::digest(raw)));
    assert_eq!(q[4][1], code);
    assert_eq!(q[4][2][0], mask);
    assert_eq!(q[4][2][1], src.len());
    assert_eq!(
        q[4][2][3],
        json!([src.iter().min().unwrap(), src.iter().max().unwrap()])
    );
    assert_eq!(q[4][4], hex::encode(a.tag));
    assert_eq!(q[4][5], hex::encode(&a.frame));
    assert_eq!(q[4][6], false);
    let cap = a.frame.len() as u64 * 2;
    assert!(a.receipt(cap - 1)[4][5].is_null());
    assert_eq!(
        read(&pin, BufReader::with_capacity(3, raw))
            .unwrap()
            .receipt(cap),
        q
    );
    assert!(compile(&pin, raw).unwrap().release(&[0; 32]).is_err());
    let (tag, bytes) = a.release(&Sha256::digest(raw).into()).unwrap();
    if code == super::super::OP {
        let p = Plan::open(&bytes, &tag).unwrap();
        assert!(
            p.segments()
                .flat_map(|(x, n)| std::iter::repeat_n(x, n))
                .eq(src.iter().copied())
        );
        assert_eq!(
            bytes,
            super::super::encode(&pin, &json!(mask), &json!([123, src])).unwrap()
        );
    } else {
        let p = Literal::open(&bytes, &tag).unwrap();
        assert_eq!(p.reads(), src.len() * mask.count_ones() as usize);
        assert!(p.ids().eq(src.iter().copied()));
        assert_eq!(bytes.len(), HEAD + 2 * src.len());
    }
}

#[test]
fn all_masks_repeats_descents_and_first_literal_after_512_spans() {
    for mask in 1..=7 {
        round(mask, &[65535, 0, 65535, 17, 17, 17, 0], 141);
        round(mask, &[9, 9, 6, 6, 3, 3, 0, 0], 112);
        round(mask, &[0], 141);
        round(mask, &[3, 3, 3, 3, 3], 112);
    }
    let mut list = vec![];
    for i in 0..513u16 {
        if i == 512 {
            round(7, &list, 112)
        }
        list.extend(std::iter::repeat_n(i % 2, 5 + i as usize % 2));
    }
    round(7, &list, 141);
    round(7, &vec![65535; LIMIT], 112);
    round(
        7,
        &(0..LIMIT)
            .map(|i| 65535 - (i % 2) as u16)
            .collect::<Vec<_>>(),
        141,
    );
    assert!(compile(&[0; 32], text(1, &vec![0; LIMIT + 1]).as_bytes()).is_err());
}

#[test]
fn malformed_mixed_or_excess_source_is_never_partially_accepted() {
    for bad in [
        "",
        "phases\n",
        "phases  c2\n",
        "phases c\n",
        "phases c0 \n",
        "phases c65536\n",
        "phases c01\n",
        "phases c+1\n",
        "phases c0\0\n",
        "phases C1\n",
        "phases c1\r\n",
        "phases c1",
        "phases c2\nphases c2\n",
        "phase_runs c1\nphases c1\n",
        "phase_counts c1 c0\nphases c0 c1\n",
        "phases c2\nphase_runs c2 c2\n",
        "phases c1\nday\n",
        "phases c1\n\n",
        "phase_counts c0\np",
    ] {
        assert!(compile(&[0; 32], bad.as_bytes()).is_err(), "{bad:?}");
    }
    let max = text(7, &vec![65535; LIMIT]);
    assert_eq!(max.len(), MAX_INPUT);
    let extra = io::Cursor::new([max.as_bytes(), b"x"].concat());
    assert_eq!(read(&[0; 32], extra).err(), Some((4, 0)));
    assert_eq!(read(&[0; 32], Fail).err(), Some((11, 0)));
}
struct Fail;
impl Read for Fail {
    fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
        Err(io::ErrorKind::Other.into())
    }
}

#[test]
fn inverse_binds_mask_order_multiplicity_revision_and_literal_extent() {
    let pin = [2; 32];
    for src in [vec![1, 4, 1, 2], vec![4; 30]] {
        let msg = text(5, &src);
        let (_, args) = commands(msg.as_bytes()).unwrap();
        let a = compile(&pin, msg.as_bytes()).unwrap();
        assert!(check(&pin, 1, args, &a.frame).is_err());
        assert!(check(&[0; 32], 5, args, &a.frame).is_err());
        assert!(check(&pin, 5, b"c1 c1 c4 c2", &a.frame).is_err());
        assert!(check(&pin, 5, &args[3..], &a.frame).is_err());
    }
    let a = compile(&pin, b"phases c0 c65535\n").unwrap();
    for b in 0..a.frame.len() {
        let mut body = a.frame.clone();
        body[b] ^= 1;
        assert!(Literal::open(&body, &a.tag).is_err());
        let short = &body[..b];
        assert!(Literal::open(short, &a.tag).is_err());
    }
    let oversized = [&a.frame[..HEAD], &vec![0; 2 * (LIMIT + 1)]].concat();
    assert!(Literal::open(&oversized, &seal(&oversized)).is_err());
}
