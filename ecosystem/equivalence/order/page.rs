use serde_json::{Value, json};
use std::io::{self, BufRead, Read, Write};
use std::process::ExitCode;

const WINDOW: u64 = 1 << 24;
const MAX: usize = 1 << 18;

pub trait Rows {
    fn count(&self) -> usize;
    fn weight(&self, index: usize) -> u64;
    fn select(&self, index: usize) -> Value;
}

impl Rows for Vec<Value> {
    fn count(&self) -> usize {
        self.len()
    }
    fn weight(&self, index: usize) -> u64 {
        escaped(&self[index])
    }
    fn select(&self, index: usize) -> Value {
        self[index].clone()
    }
}

struct Session<T> {
    records: Vec<T>,
    left: u64,
    reserve: u64,
}

fn number(q: &Value, k: &str, default: u64, max: u64) -> Option<u64> {
    let n = match q.get(k) {
        None => default,
        Some(v) => v.as_u64()?,
    };
    (n <= max).then_some(n)
}

#[derive(Default)]
struct Escaped(u64);

impl io::Write for Escaped {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.0 +=
            buf.len() as u64 + buf.iter().filter(|&&b| b == b'"' || b == b'\\').count() as u64;
        Ok(buf.len())
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

fn escaped(v: &Value) -> u64 {
    let mut tally = Escaped::default();
    serde_json::to_writer(&mut tally, v).unwrap();
    tally.0
}

pub(super) fn charge(v: &Value) -> u64 {
    escaped(v) + 7
}

pub(super) fn digits(n: usize) -> u64 {
    u64::from(n.max(1).ilog10()) + 1
}

impl<T: Rows> Session<T> {
    fn page(&self, q: &Value, cap: u64) -> Value {
        let bad = |n: u64| json!({"left":self.left,"fault":n});
        let Some(options) = q.as_object() else {
            return bad(27);
        };
        if options.keys().any(|k| {
            !matches!(
                k.as_str(),
                "get" | "from" | "take" | "tokens" | "remaining" | "reserve"
            )
        }) {
            return bad(27);
        }
        let (Some(id), Some(start), Some(size)) = (
            number(q, "get", 1, u32::MAX as u64),
            number(q, "from", 0, 4096),
            number(q, "take", 12, 64),
        ) else {
            return bad(27);
        };
        let Some(rows) = self.records.get(id.wrapping_sub(1) as usize) else {
            return bad(36);
        };
        let n = rows.count();
        let first = start as usize;
        if first > n {
            return bad(25);
        }
        let mut result = json!({"ref":id,"n":n,"left":self.left});
        if size == 0 {
            return result;
        }
        result["data"] = Value::Array(Vec::new());
        if first == n {
            return result;
        }
        let end = (first + size as usize).min(n);
        let base = charge(&result);
        result["next"] = json!({"get":id,"from":0});
        let with_next = charge(&result) - 1;
        let mut stop = first;
        let mut need = 0;
        let mut body = 0;
        for i in first..end {
            body += u64::from(i != first) + rows.weight(i);
            let after = i + 1;
            let cost = body
                + if after == n {
                    base
                } else {
                    with_next + digits(after)
                };
            if i == first {
                need = cost;
            }
            if cost <= cap {
                stop = after;
            } else if end < n || base + body > cap {
                break;
            }
        }
        if stop == first {
            return json!({"next":{"get":id,"from":first,"tokens":need},"left":self.left});
        }
        result["data"] = Value::Array((first..stop).map(|i| rows.select(i)).collect());
        if stop < n {
            result["next"]["from"] = stop.into();
        } else {
            result.as_object_mut().unwrap().remove("next");
        }
        result
    }

    fn answer(&mut self, q: Value) -> Option<Value> {
        let left = number(&q, "remaining", self.left, WINDOW)?;
        let reserve = number(&q, "reserve", self.reserve, WINDOW)?;
        let room = left.saturating_sub(reserve);
        let tokens = number(&q, "tokens", (room / 4).clamp(112, 384), u64::MAX)?;
        self.left = left;
        self.reserve = reserve;
        let cap = tokens.min(room).min(4096);
        let mut result = if cap < 112 {
            json!({"need":112,"left":left})
        } else {
            self.page(&q, cap)
        };
        let cost = charge(&result);
        if cost > cap {
            return None;
        }
        self.left -= cost;
        result["left"] = self.left.into();
        Some(result)
    }
}

fn stream() -> io::Result<()> {
    let path = std::env::current_exe()?
        .parent()
        .and_then(|p| p.parent())
        .ok_or(io::ErrorKind::InvalidInput)?
        .join(match env!("CARGO_PKG_NAME") {
            "zyme-order" => "order-evidence.json",
            _ => concat!(env!("CARGO_PKG_NAME"), "-evidence.json"),
        });
    let mut raw = Vec::new();
    std::fs::File::open(path)?
        .take(MAX as u64 + 1)
        .read_to_end(&mut raw)?;
    if raw.len() > MAX {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let records: Vec<Vec<Value>> = serde_json::from_slice(&raw)?;
    if records.len() > 8 || records.iter().any(|r| r.len() > 4096) {
        return Err(io::ErrorKind::InvalidData.into());
    }
    drop(raw);
    choose(&mut io::stdin().lock(), &mut io::stdout().lock(), records)
}

pub fn choose<T: Rows>(
    input: &mut impl BufRead,
    out: &mut impl Write,
    records: Vec<T>,
) -> io::Result<()> {
    let mut session = Session {
        records,
        left: 4096,
        reserve: 0,
    };
    let mut line = Vec::new();
    loop {
        line.clear();
        if input
            .by_ref()
            .take(MAX as u64 + 1)
            .read_until(b'\n', &mut line)?
            == 0
        {
            return Ok(());
        }
        if line.len() > MAX {
            return Err(io::ErrorKind::InvalidData.into());
        }
        let result = match serde_json::from_slice::<(u8, Value)>(&line) {
            Ok((52, q)) => session.answer(q),
            _ => None,
        };
        writeln!(out, "[52,{}]", result.as_ref().unwrap_or(&Value::Null))?;
        out.flush()?;
    }
}

pub fn serve() -> ExitCode {
    if stream().is_ok() {
        ExitCode::SUCCESS
    } else {
        ExitCode::from(4)
    }
}

#[cfg(test)]
mod page_tests {
    use super::*;
    use std::cell::Cell;
    use std::collections::BTreeSet;

    fn cost(v: &Value) -> u64 {
        serde_json::to_vec(&v.to_string()).unwrap().len() as u64 + 5
    }

    fn compare(rows: Vec<Value>, start: usize, take: usize, id: usize) {
        let left = 8192u64;
        let n = rows.len();
        let page = |end: usize| {
            let mut v = json!({"ref":id,"n":n,"left":left});
            if take != 0 {
                v["data"] = json!(&rows[start..end]);
                if end < n {
                    v["next"] = json!({"get":id,"from":end});
                }
            }
            assert_eq!(charge(&v), cost(&v));
            (cost(&v), v)
        };
        let candidates: Vec<_> = if take == 0 || start == n {
            vec![page(start)]
        } else {
            ((start + 1)..=(start + take).min(n)).map(page).collect()
        };
        let mut caps = BTreeSet::from([112, 128, 255, 256, 384, 512, 1024, 2048, 4096]);
        for &(v, _) in &candidates {
            caps.extend([v - 1, v, v + 1]);
        }
        let mut records = vec![Vec::new(); id];
        records[id - 1] = rows;
        let mut s = Session {
            records,
            left,
            reserve: 0,
        };
        for cap in caps.into_iter().filter(|c| (112..=4096).contains(c)) {
            let mut expected = candidates
                .iter()
                .rev()
                .find(|(w, _)| *w <= cap)
                .map(|(_, v)| v.clone())
                .unwrap_or_else(
                    || json!({"next":{"get":id,"from":start,"tokens":candidates[0].0},"left":left}),
                );
            let charged = cost(&expected);
            expected["left"] = (left - charged).into();
            let got =
                s.answer(json!({"get":id,"from":start,"take":take,"remaining":left,"tokens":cap}));
            assert_eq!(
                got,
                Some(expected),
                "n={n} first={start} take={take} cap={cap}"
            );
        }
    }

    #[test]
    fn all_fit_boundaries_match_double_encoded_envelopes() {
        compare(vec![], 0, 64, 1);
        compare(vec![json!("x".repeat(34)), json!(0)], 0, 2, 1);
        for len in [2usize, 11, 58, 101, 1001, 4096] {
            let rows: Vec<_> = (0..len)
                .map(|i| match i % 6 {
                    0 => json!(["ab\"\\\n\u{0}", "\u{1f}한글", i]),
                    1 => json!(i),
                    2 => json!({"a":false,"b":null,"c":[u64::MAX,1.25]}),
                    3 => json!("P".repeat(130)),
                    4 => json!("😀"),
                    _ => json!([]),
                })
                .collect();
            for (j, start) in [len - 2, len.saturating_sub(10), len]
                .into_iter()
                .enumerate()
            {
                compare(rows.clone(), start, [2, 10, 64][j], 1 + j * 7);
            }
            if len == 58 {
                compare(rows.clone(), 0, 64, 10);
            }
            compare(rows, 1, 0, 1);
        }
    }

    struct Probe(Cell<usize>);
    impl Rows for Probe {
        fn count(&self) -> usize {
            4096
        }
        fn weight(&self, _: usize) -> u64 {
            2056
        }
        fn select(&self, _: usize) -> Value {
            self.0.set(self.0.get() + 1);
            json!([0, "a".repeat(2048)])
        }
    }
    #[test]
    fn only_returned_chunks_materialize() {
        let mut s = Session {
            records: vec![Probe(Cell::new(0))],
            left: 8192,
            reserve: 512,
        };
        assert_eq!(s.answer(json!({"take":0})).unwrap()["n"], 4096);
        let ask = s
            .answer(json!({"from":3400,"take":64,"tokens":112}))
            .unwrap();
        assert!(ask.get("next").is_some());
        assert_eq!(s.records[0].0.get(), 0);
        let next = s.answer(ask["next"].clone()).unwrap();
        assert_eq!(next["data"].as_array().unwrap().len(), 1);
        assert_eq!(next["next"], json!({"get":1,"from":3401}));
        assert_eq!(s.records[0].0.get(), 1);
    }
}
