use std::io::Write;
use std::ops::Range;

mod prefix;
pub use prefix::prefix;

const TAG: u8 = 98;
const VERSION: u8 = 1;
const HEADER: usize = 5;
const MAX_COUNT: usize = 65_536;
const MAX_PERIOD: usize = 256;
const MAX_ROW: usize = 16_384;
const MAX_LIMIT: usize = 8_388_608;
pub const MAX_FRAME: usize = HEADER + MAX_PERIOD * MAX_ROW;
const _: () = assert!(MAX_COUNT <= usize::MAX / MAX_ROW);

pub fn selects(n: usize, p: usize) -> bool {
    n <= MAX_COUNT && (1..=MAX_PERIOD).contains(&p) && n >= p + 2
}

fn boundaries(rows: &[u8], p: usize) -> Result<[usize; MAX_PERIOD + 1], (u32, usize)> {
    if rows.len() > MAX_FRAME - HEADER {
        return Err((4, rows.len()));
    }
    let mut edges = [0; MAX_PERIOD + 1];
    let mut start = 0;
    for (i, edge) in edges[1..=p].iter_mut().enumerate() {
        let row = &rows[start..];
        if row.is_empty() {
            return Err((25, i));
        }
        let end = row
            .iter()
            .take(MAX_ROW)
            .position(|&b| b < 32)
            .ok_or((27, i))?;
        if end < 2 || row[0] != b'{' || row[end - 1] != b'}' || row[end] != b'\n' {
            return Err((27, i));
        }
        start += end + 1;
        *edge = start;
    }
    if start != rows.len() {
        return Err((25, p));
    }
    Ok(edges)
}

pub fn pack(n: usize, p: usize, rows: &[u8]) -> Result<Vec<u8>, (u32, usize)> {
    if !selects(n, p) {
        return Err((4, if (1..=MAX_COUNT).contains(&n) { 3 } else { 2 }));
    }
    boundaries(rows, p)?;
    let [lo, hi] = ((n - 1) as u16).to_le_bytes();
    let mut frame = Vec::with_capacity(HEADER + rows.len());
    frame.extend([TAG, VERSION, lo, hi, (p - 1) as u8]);
    frame.extend_from_slice(rows);
    Ok(frame)
}

struct Frame<'a> {
    n: usize,
    p: usize,
    rows: &'a [u8],
}

impl<'a> Frame<'a> {
    fn header(frame: &'a [u8], offset: usize) -> Result<Self, (u32, usize)> {
        let [TAG, VERSION, lo, hi, last, rows @ ..] = frame else {
            return Err((9, 0));
        };
        let n = usize::from(u16::from_le_bytes([*lo, *hi])) + 1;
        let p = usize::from(*last) + 1;
        if !selects(n, p) {
            return Err((4, 4));
        }
        if offset >= n {
            return Err((4, 0));
        }
        Ok(Self { n, p, rows })
    }

    fn emit(
        &self,
        edges: &[usize],
        range: Range<usize>,
        out: &mut impl Write,
    ) -> Result<(), (u32, usize)> {
        for i in range {
            let slot = i % self.p;
            write_piece(&self.rows[edges[slot]..edges[slot + 1]], i, out)?;
        }
        Ok(())
    }
}

fn write_piece(mut bytes: &[u8], i: usize, out: &mut impl Write) -> Result<(), (u32, usize)> {
    while !bytes.is_empty() {
        match out.write(bytes) {
            Ok(written) if written > 0 && written <= bytes.len() => bytes = &bytes[written..],
            _ => return Err((11, i)),
        }
    }
    Ok(())
}

pub fn expand(
    frame: &[u8],
    offset: usize,
    take: usize,
    limit: usize,
    mut out: impl Write,
) -> Result<(), (u32, usize)> {
    let frame = Frame::header(frame, offset)?;
    if take == 0 || take > frame.n - offset {
        return Err((4, 1));
    }
    if !(1..=MAX_LIMIT).contains(&limit) {
        return Err((4, 2));
    }
    let edges = boundaries(frame.rows, frame.p)?;
    let prefix = |i: usize| (i / frame.p) * frame.rows.len() + edges[i % frame.p];
    let end = offset + take;
    if prefix(end) - prefix(offset) > limit {
        return Err((4, 2));
    }
    frame.emit(&edges, offset..end, &mut out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{self, ErrorKind};

    pub(super) struct NoOutput;

    impl Write for NoOutput {
        fn write(&mut self, _: &[u8]) -> io::Result<usize> {
            panic!()
        }

        fn flush(&mut self) -> io::Result<()> {
            panic!()
        }
    }

    #[test]
    fn selection_requires_two_saved_rows_for_every_period() {
        for p in 1..=256 {
            let rows = b"{}\n".repeat(p);
            for n in [p - 1, p, p + 1] {
                assert!(!selects(n, p));
                assert!(pack(n, p, &rows).is_err());
            }
            let frame = pack(p + 2, p, &rows).unwrap();
            assert_eq!(frame.len() + 1, 3 * (p + 2));
            assert_eq!(frame[4] as usize + 1, p);
            assert!(selects(65536, p));
        }
        for (n, p) in [
            (0, 1),
            (4, 0),
            (65537, 1),
            (65536, 257),
            (usize::MAX, 1),
            (65536, usize::MAX),
        ] {
            assert!(!selects(n, p));
            assert!(pack(n, p, b"{}\n").is_err());
        }
        assert!(pack(2, 1, b"{ab}\n").is_err());
        assert!(pack(2, 1, b"{abc}\n").is_err());
        assert_eq!(pack(3, 1, b"{}\n").unwrap(), [98, 1, 2, 0, 0, 123, 125, 10]);
    }

    #[test]
    fn every_rotated_page_matches_the_opaque_input_with_exact_budget() {
        let period: [&[u8]; 4] = [b"{}\n", b"{\xff\x7f}\n", b"{ }{ }\n", b"{\\n}\n"];
        let pattern = period.concat();
        let frame = pack(23, 4, &pattern).unwrap();
        assert_eq!(&frame[..5], &[98, 1, 22, 0, 3]);
        assert_eq!(&frame[5..], &pattern);
        let plain: Vec<_> = period.into_iter().cycle().take(23).collect();
        for offset in 0..plain.len() {
            for end in offset + 1..=plain.len() {
                let want = plain[offset..end].concat();
                let mut got = Vec::new();
                expand(&frame, offset, end - offset, want.len(), &mut got).unwrap();
                assert_eq!(got, want);
                assert!(expand(&frame, offset, end - offset, want.len() - 1, NoOutput).is_err());
            }
        }
    }

    #[test]
    fn rejects_invalid_windows_before_output() {
        let frame = pack(65536, 1, b"{}\n").unwrap();
        for (offset, take, limit) in [
            (0, 0, 3),
            (0, 1, 0),
            (0, 1, MAX_LIMIT + 1),
            (0, 1, usize::MAX),
            (65536, 1, 3),
            (65535, 2, 6),
            (1, usize::MAX, 6),
            (usize::MAX, 2, 6),
            (0, 65537, MAX_LIMIT),
            (0, 65536, 3 * 65536 - 1),
        ] {
            assert!(expand(&frame, offset, take, limit, NoOutput).is_err());
        }
        let mut all = Vec::new();
        expand(&frame, 0, 65536, 3 * 65536, &mut all).unwrap();
        assert_eq!(all, b"{}\n".repeat(65536));
    }

    #[test]
    fn short_frames_wrong_headers_and_extra_bytes_reject() {
        let frame = pack(5, 2, b"{}\n{a}\n").unwrap();
        for len in 0..frame.len() {
            assert!(expand(&frame[..len], 0, 1, 3, NoOutput).is_err());
        }
        for (at, byte) in [
            (0, 77),
            (1, 0),
            (1, 2),
            (2, 0),
            (2, 1),
            (2, 2),
            (4, 0),
            (4, 2),
        ] {
            let mut bad = frame.clone();
            bad[at] = byte;
            assert!(expand(&bad, 0, 1, 3, NoOutput).is_err());
        }
        for suffix in [b"x".as_slice(), b"\0", b"\n", b"{}\n"] {
            let mut bad = frame.clone();
            bad.extend_from_slice(suffix);
            assert!(expand(&bad, 0, 1, 3, NoOutput).is_err());
            assert!(pack(5, 2, &bad[HEADER..]).is_err());
        }
    }

    #[test]
    fn validates_every_row_including_unrequested_bytes() {
        let frame = pack(6, 3, b"{x}\n{}\n{y}\n").unwrap();
        for control in 0..32 {
            for (at, offset) in [(6, 2), (13, 0)] {
                let mut bad = frame.clone();
                bad[at] = control;
                assert!(expand(&bad, offset, 1, 4, NoOutput).is_err());
                assert!(pack(6, 3, &bad[HEADER..]).is_err());
            }
        }
        for tail in [
            b"".as_slice(),
            b"\n",
            b"}\n",
            b"{\n",
            b"{}\r\n",
            b"[a}\n",
            b"{a]\n",
            b"{}",
        ] {
            let mut bad = frame[..12].to_vec();
            bad.extend_from_slice(tail);
            assert!(expand(&bad, 0, 1, 4, NoOutput).is_err());
            assert!(pack(6, 3, &bad[HEADER..]).is_err());
        }
    }

    #[test]
    fn frame_row_and_output_maxima_are_inclusive() {
        let mut row = vec![b'a'; 16384];
        row[0] = b'{';
        row[16382..].copy_from_slice(b"}\n");
        let mut body = row.repeat(256);
        body[255 * 16384 + 1] = b'z';
        let mut frame = pack(65536, 256, &body).unwrap();
        assert_eq!(frame.len(), 5 + 256 * 16384);
        assert_eq!(frame.len(), MAX_FRAME);
        assert_eq!(frame[..5], [98, 1, 255, 255, 255]);
        let mut last = Vec::new();
        expand(&frame, 65535, 1, 16384, &mut last).unwrap();
        assert_eq!(last, body[255 * 16384..]);
        frame.push(0);
        assert!(expand(&frame, 0, 1, MAX_LIMIT, NoOutput).is_err());
        assert!(pack(65536, 256, &frame[HEADER..]).is_err());

        let frame = pack(65535, 1, &row).unwrap();
        assert_eq!(frame[..5], [98, 1, 254, 255, 0]);
        expand(&frame, 65023, 512, 8388608, io::sink()).unwrap();
        assert!(expand(&frame, 0, 512, MAX_LIMIT - 1, NoOutput).is_err());
        assert!(expand(&frame, 0, 513, MAX_LIMIT, NoOutput).is_err());
        assert!(expand(&frame, 0, 65535, MAX_LIMIT, NoOutput).is_err());
        let mut bad = frame;
        bad.insert(HEADER + 1, b'b');
        assert!(pack(65535, 1, &bad[HEADER..]).is_err());
        assert!(expand(&bad, 0, 1, MAX_LIMIT, NoOutput).is_err());
    }

    #[test]
    fn short_writes_advance_and_faults_stop_at_the_logical_index() {
        struct Partial {
            bytes: Vec<u8>,
            interrupted: bool,
            stopped: bool,
        }

        impl Write for Partial {
            fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
                assert!(!self.stopped);
                if self.bytes.len() == 5 {
                    self.stopped = true;
                    if self.interrupted {
                        return Err(ErrorKind::Interrupted.into());
                    }
                    return Ok(0);
                }
                self.bytes.push(buf[0]);
                Ok(1)
            }

            fn flush(&mut self) -> io::Result<()> {
                panic!()
            }
        }

        let frame = pack(9, 2, b"{a}\n{b}\n").unwrap();
        for interrupted in [false, true] {
            let mut output = Partial {
                bytes: Vec::new(),
                interrupted,
                stopped: false,
            };
            assert_eq!(expand(&frame, 3, 4, 16, &mut output), Err((11, 4)));
            assert_eq!(output.bytes, b"{b}\n{");
            assert!(output.stopped);
        }
    }
}
