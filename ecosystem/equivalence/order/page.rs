use serde_json::{Value, json};
use std::io::{self, BufRead, Read, Write};
use std::process::ExitCode;

const WINDOW: u64 = 1 << 24;
const MAX: usize = 1 << 18;

struct Session {
    records: Vec<Vec<Value>>,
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

fn charge(v: &Value) -> u64 {
    serde_json::to_vec(&v.to_string()).unwrap().len() as u64 + 5
}

impl Session {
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
        let n = rows.len();
        let first = start as usize;
        if first > n {
            return bad(25);
        }
        let mut result = json!({"ref":id,"n":n,"left":self.left});
        if size == 0 {
            return result;
        }
        let end = (first + size as usize).min(n);
        for after in (first..=end).rev() {
            if after == first && first < n {
                break;
            }
            result["data"] = json!(&rows[first..after]);
            if after < n {
                result["next"] = json!({"get":id,"from":after})
            }
            if charge(&result) <= cap {
                return result;
            }
        }
        json!({"next":{"get":id,"from":first,"tokens":charge(&result)},"left":self.left})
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
    let mut session = Session {
        records,
        left: 4096,
        reserve: 0,
    };
    let mut input = io::stdin().lock();
    let mut output = io::stdout().lock();
    let mut line = Vec::new();
    loop {
        line.clear();
        if input
            .by_ref()
            .take(MAX as u64 + 1)
            .read_until(b'\n', &mut line)?
            == 0
        {
            break;
        }
        if line.len() > MAX {
            return Err(io::ErrorKind::InvalidData.into());
        }
        let result = match serde_json::from_slice::<(u8, Value)>(&line) {
            Ok((52, q)) => session.answer(q),
            _ => None,
        };
        writeln!(output, "{}", json!([52, result]))?;
        output.flush()?;
    }
    Ok(())
}

pub fn serve() -> ExitCode {
    if stream().is_ok() {
        ExitCode::SUCCESS
    } else {
        ExitCode::from(4)
    }
}
