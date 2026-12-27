use super::{Frame, MAX_LIMIT, boundaries, write_piece};
use std::io::Write;

const DESCRIPTOR: usize = 16;

pub fn prefix(
    frame: &[u8],
    offset: usize,
    budget: usize,
    mut out: impl Write,
) -> Result<(), (u32, usize)> {
    let frame = Frame::header(frame, offset)?;
    if !(DESCRIPTOR..=MAX_LIMIT).contains(&budget) {
        return Err((4, 1));
    }
    let edges = boundaries(frame.rows, frame.p)?;
    let room = budget - DESCRIPTOR;
    let cycles = ((frame.n - offset) / frame.p).min(room / frame.rows.len());
    let mut next = offset + cycles * frame.p;
    let mut bytes = cycles * frame.rows.len();
    let mut needed = 0u16;
    while next < frame.n {
        let slot = next % frame.p;
        let len = edges[slot + 1] - edges[slot];
        if len > room - bytes {
            needed = len as u16;
            break;
        }
        next += 1;
        bytes += len;
    }
    let mut descriptor = [0; DESCRIPTOR];
    descriptor[..2].copy_from_slice(&[100, 1]);
    descriptor[2..6].copy_from_slice(&((next - offset) as u32).to_le_bytes());
    descriptor[6..10].copy_from_slice(&(bytes as u32).to_le_bytes());
    descriptor[10..14].copy_from_slice(&(next as u32).to_le_bytes());
    descriptor[14..].copy_from_slice(&needed.to_le_bytes());
    write_piece(&descriptor, offset, &mut out)?;
    frame.emit(&edges, offset..next, &mut out)
}

#[cfg(test)]
mod tests {
    use super::super::{expand, pack, tests::NoOutput};
    use super::*;
    use std::io;

    fn fields(reply: &[u8]) -> [usize; 4] {
        assert_eq!(&reply[..2], &[100, 1]);
        let word = |i| u32::from_le_bytes(reply[i..i + 4].try_into().unwrap()) as usize;
        [
            word(2),
            word(6),
            word(10),
            u16::from_le_bytes(reply[14..16].try_into().unwrap()) as usize,
        ]
    }

    fn row(len: usize, byte: u8) -> Vec<u8> {
        let mut row = vec![byte; len];
        row[0] = b'{';
        row[len - 2..].copy_from_slice(b"}\n");
        row
    }

    #[test]
    fn every_small_budget_matches_a_linear_scan_of_unequal_rotations() {
        let rows: [&[u8]; 5] = [b"{}\n", b"{a b cd}\n", b"{\xff}\n", b"{ }{ }\n", b"{\\n}\n"];
        for p in 1..=rows.len() {
            let n = 4 * p + 3;
            let frame = pack(n, p, &rows[..p].concat()).unwrap();
            let plain: Vec<_> = rows[..p].iter().copied().cycle().take(n).collect();
            for offset in 0..n {
                let full: usize = plain[offset..].iter().map(|r| r.len()).sum();
                for budget in 16..=17 + full {
                    let mut end = offset;
                    let mut payload = Vec::new();
                    for row in &plain[offset..] {
                        if 16 + payload.len() + row.len() > budget {
                            break;
                        }
                        payload.extend_from_slice(row);
                        end += 1;
                    }
                    let needed = plain.get(end).map_or(0, |row| row.len());
                    let mut reply = Vec::new();
                    prefix(&frame, offset, budget, &mut reply).unwrap();
                    assert_eq!(fields(&reply), [end - offset, payload.len(), end, needed]);
                    assert_eq!(reply[16..], payload);
                    assert!(reply.len() <= budget);
                    assert!(needed == 0 || reply.len() + needed > budget);
                }
            }
        }
    }

    #[test]
    fn windows_compose_across_wrap_and_tail_and_signal_a_stalled_offset() {
        let pattern = [3, 997, 17, 247, 5].map(|len| row(len, b'x')).concat();
        let frame = pack(8, 5, &pattern).unwrap();
        let mut complete = Vec::new();
        expand(&frame, 0, 8, 2286, &mut complete).unwrap();
        let mut joined = Vec::new();
        let mut at = 0;
        for (budget, want) in [
            (1016, [2, 1000, 2, 17]),
            (1040, [4, 272, 6, 997]),
            (1012, [0, 0, 6, 997]),
            (1013, [1, 997, 7, 17]),
            (1416, [1, 17, 8, 0]),
        ] {
            let mut reply = Vec::new();
            prefix(&frame, at, budget, &mut reply).unwrap();
            let actual = fields(&reply);
            assert_eq!(actual, want);
            assert_eq!(reply.len(), 16 + actual[1]);
            joined.extend_from_slice(&reply[16..]);
            at = actual[2];
        }
        assert_eq!(joined, complete);
    }

    #[test]
    fn maximum_count_and_period_use_full_width_descriptor_fields() {
        let frame = pack(65536, 1, b"{}\n").unwrap();
        let mut reply = Vec::new();
        prefix(&frame, 0, 16 + 3 * 65536, &mut reply).unwrap();
        assert_eq!(
            reply[..16],
            [100, 1, 0, 0, 1, 0, 0, 0, 3, 0, 0, 0, 1, 0, 0, 0]
        );
        assert_eq!(reply[16..], b"{}\n".repeat(65536));

        let mut pattern = b"{}\n".repeat(255);
        let last = row(16384, 0xff);
        pattern.extend_from_slice(&last);
        let frame = pack(65536, 256, &pattern).unwrap();
        for budget in [16, 16 + 16383] {
            reply.clear();
            prefix(&frame, 65535, budget, &mut reply).unwrap();
            assert_eq!(
                reply,
                [100, 1, 0, 0, 0, 0, 0, 0, 0, 0, 255, 255, 0, 0, 0, 64]
            );
        }
        reply.clear();
        prefix(&frame, 65535, 16 + 16384, &mut reply).unwrap();
        assert_eq!(fields(&reply), [1, 16384, 65536, 0]);
        assert_eq!(reply[16..], last);
        reply.clear();
        prefix(&frame, 255, 16 + 16384 + 3, &mut reply).unwrap();
        assert_eq!(fields(&reply), [2, 16387, 257, 3]);
        assert_eq!(reply[16..], [&last[..], b"{}\n"].concat());
    }

    #[test]
    fn upper_budget_includes_the_descriptor_even_for_many_cycles() {
        #[derive(Default)]
        struct Count {
            header: [u8; 16],
            bytes: usize,
        }

        impl Write for Count {
            fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
                if self.bytes < 16 {
                    let n = buf.len().min(16 - self.bytes);
                    self.header[self.bytes..self.bytes + n].copy_from_slice(&buf[..n]);
                }
                self.bytes += buf.len();
                Ok(buf.len())
            }

            fn flush(&mut self) -> io::Result<()> {
                panic!()
            }
        }

        let pattern = [row(16368, b'a'), row(16336, b'b')].concat();
        let frame = pack(65536, 2, &pattern).unwrap();
        let exact = 8_388_608;
        let mut count = Count::default();
        prefix(&frame, 0, exact, &mut count).unwrap();
        assert_eq!(count.bytes, exact);
        assert_eq!(fields(&count.header), [513, exact - 16, 513, 16336]);
        let mut short = Count::default();
        prefix(&frame, 0, exact - 1, &mut short).unwrap();
        assert_eq!(short.bytes, 16 + 256 * pattern.len());
        assert_eq!(fields(&short.header), [512, short.bytes - 16, 512, 16368]);
    }

    #[test]
    fn no_descriptor_on_invalid_arguments_or_unrequested_damage() {
        let frame = pack(7, 3, b"{a}\n{}\n{z}\n").unwrap();
        for (offset, budget) in [
            (0, 0),
            (0, 15),
            (0, 8388609),
            (0, usize::MAX),
            (7, 16),
            (usize::MAX, 16),
        ] {
            assert!(prefix(&frame, offset, budget, NoOutput).is_err());
        }
        for len in 0..frame.len() {
            assert!(prefix(&frame[..len], 0, 16, NoOutput).is_err());
        }
        for (i, b) in [
            (0, 99),
            (1, 2),
            (2, 3),
            (4, 1),
            (4, 3),
            (6, 0),
            (13, 31),
            (14, b']'),
        ] {
            let mut bad = frame.clone();
            bad[i] = b;
            for (offset, budget) in [(0, 16), (0, 20), (1, 19), (6, 22)] {
                assert!(prefix(&bad, offset, budget, NoOutput).is_err());
            }
        }
        for extra in [b"{}\n".as_slice(), b"\n", b"\0"] {
            let mut bad = frame.clone();
            bad.extend_from_slice(extra);
            assert!(prefix(&bad, 0, 20, NoOutput).is_err());
        }
        let mut bad = frame[..12].to_vec();
        bad.extend_from_slice(&row(16385, b'x'));
        assert_eq!(prefix(&bad, 0, 20, NoOutput), Err((27, 2)));
        assert_eq!(expand(&bad, 0, 0, 0, NoOutput), Err((4, 1)));
        assert_eq!(expand(&bad, 0, 1, 0, NoOutput), Err((4, 2)));
        assert_eq!(expand(&bad, 0, 1, 4, NoOutput), Err((27, 2)));
    }

    #[test]
    fn short_writers_report_descriptor_and_payload_positions() {
        let frame = pack(8, 2, b"{}\n{a}\n").unwrap();
        for (len, index) in [(0, 3), (15, 3), (16, 3), (19, 3), (20, 4), (22, 4)] {
            let mut out = [0; 23];
            assert_eq!(prefix(&frame, 3, 23, &mut out[..len]), Err((11, index)));
        }
    }
}
