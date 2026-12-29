use super::{Value, json};
use std::io::{self, Write};

struct Size(usize);

impl Write for Size {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.0 += bytes.len();
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

fn digits(n: usize) -> usize {
    n.max(1).ilog10() as usize + 1
}

pub(super) fn emit(stamp: String, start: usize, rows: Vec<Value>, cap: usize) -> Option<Value> {
    let total = rows.len();
    if start > total {
        return None;
    }
    let mut bytes = Size(b"[\"\",,null,[]]\n".len() + stamp.len() + digits(total));
    let cursor = b"[\"\",]".len() + stamp.len() - b"null".len();
    let mut page = Vec::new();
    for (i, row) in rows.into_iter().enumerate().skip(start) {
        bytes.0 += usize::from(i != start);
        serde_json::to_writer(&mut bytes, &row).ok()?;
        let n = bytes.0
            + if i + 1 == total {
                0
            } else {
                cursor + digits(i + 1)
            };
        if n > cap {
            if i == start {
                return Some(json!([-1, 4, n]));
            }
            break;
        }
        page.push(row);
    }
    let index = start + page.len();
    let next = if index < total {
        json!([&stamp, index])
    } else {
        Value::Null
    };
    Some(Value::Array(vec![
        stamp.into(),
        total.into(),
        next,
        Value::Array(page),
    ]))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn oracle(stamp: &str, start: usize, rows: &[Value], cap: usize) -> Option<Value> {
        if start > rows.len() {
            return None;
        }
        let mut last = json!([stamp, rows.len(), null, []]);
        for i in start..rows.len() {
            let next = (i + 1 != rows.len()).then(|| json!([stamp, i + 1]));
            let trial = json!([stamp, rows.len(), next, rows[start..=i]]);
            let n = serde_json::to_vec(&trial).ok()?.len() + 1;
            if n > cap {
                if i == start {
                    return Some(json!([-1, 4, n]));
                }
                break;
            }
            last = trial;
        }
        Some(last)
    }

    #[test]
    fn exact_lf_escaping_cursor_thresholds_and_terminal_shrink() {
        let stamp = "ab".repeat(16);
        let data = (0..101)
            .map(|n| match n % 4 {
                0 => json!(["λ\n\u{0}\t\"\\", u64::MAX, n]),
                1 => json!(null),
                2 => json!({"k":[-0.5,true,{}]}),
                _ => json!("x".repeat(n + 11)),
            })
            .collect::<Vec<_>>();
        for n in [0, 1, 2, 9, 10, 11, 99, 100, 101] {
            let rows = &data[..n];
            for start in [0, 1, 8, 9, 10, 98, 99, 100, n, n + 1] {
                for cap in [128, 129, 191, 192, 255, 256, 321, 500, 768, 4096] {
                    let want = oracle(&stamp, start, rows, cap);
                    assert_eq!(emit(stamp.clone(), start, rows.to_vec(), cap), want);
                }
            }
        }
        let rows = &data[3..11];
        for cap in 45..360 {
            assert_eq!(
                emit(stamp.clone(), 0, rows.to_vec(), cap),
                oracle(&stamp, 0, rows, cap)
            );
        }
    }
}
