use super::{Event, MAX_EVENTS, R, Value, event, json, post::valid};
use crate::agent::Reply;
use serde::{Deserialize, Serialize, de::SeqAccess};

const START: usize = 16;
const PERIOD: usize = 64;
const LIMITS: [u64; 4] = [7, 65535, 65535, 1_000_000_000];

#[derive(Clone, Copy)]
pub(crate) struct Word(u64);

impl Word {
    pub(super) fn pack(event: Event) -> Option<[u8; 8]> {
        Some(Self::encode(event)?.0.to_le_bytes())
    }

    pub(super) fn unpack(bytes: [u8; 8]) -> Option<Event> {
        let event = Self(u64::from_le_bytes(bytes)).decode();
        (Self::pack(event)? == bytes).then_some(event)
    }

    fn encode(e @ [op, who, arg, n]: Event) -> Option<Self> {
        if !valid(e) {
            return None;
        }
        let (kind, lo) = if op <= 4 { (0, op) } else { (op - 4, arg) };
        let code = Self((n << 34) | (kind << 32) | (who << 16) | lo);
        (code.decode() == e).then_some(code)
    }
    fn decode(self) -> Event {
        let kind = self.0 >> 32 & 3;
        let lo = self.0 & 65535;
        let (op, arg) = if kind == 0 { (lo, 0) } else { (kind + 4, lo) };
        [op, self.0 >> 16 & 65535, arg, self.0 >> 34]
    }
}
impl Serialize for Word {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        self.decode().serialize(s)
    }
}
struct Words(Vec<Word>);
impl<'de> Deserialize<'de> for Words {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        struct Events;
        impl<'de> serde::de::Visitor<'de> for Events {
            type Value = Words;
            fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
                f.write_str("events")
            }
            fn visit_seq<M: SeqAccess<'de>>(self, mut seq: M) -> Result<Words, M::Error> {
                let mut rows = Vec::new();
                while let Some(e) = seq.next_element::<Event>()? {
                    if rows.len() >= MAX_EVENTS {
                        return Err(serde::de::Error::custom("limit"));
                    }
                    rows.push(Word::encode(e).ok_or_else(|| serde::de::Error::custom("event"))?);
                }
                Ok(Words(rows))
            }
        }
        d.deserialize_seq(Events)
    }
}

pub(crate) fn wire(input: &[u8]) -> Option<Reply> {
    if !input.starts_with(b"[64,3,[") {
        return None;
    }
    let (64, 3, Words(rows)) = serde_json::from_slice::<(u8, u8, Words)>(input).ok()? else {
        return None;
    };
    let (bytes, program) = fit(&rows, false, |row, _| Ok(row.decode())).ok()?;
    Some(match program {
        Some(value) => Reply::Json(value),
        None => Reply::WriteRows(bytes, rows),
    })
}

#[derive(Clone, Copy, Default)]
struct Lane {
    first: u64,
    step: u64,
    modulus: u64,
}

impl Lane {
    fn parse(raw: &Value, field: usize, i: usize, cap: u64) -> R<Self> {
        let read = |v: &Value| v.as_u64().filter(|&x| x <= cap).ok_or((27, i));
        let Some(a) = raw.as_array() else {
            return Ok(Self {
                first: read(raw)?,
                step: 0,
                modulus: 0,
            });
        };
        if field == 0 {
            return Err((27, i));
        }
        let (first, step, modulus) = match a.as_slice() {
            [a, b] => (read(a)?, read(b)?, 0),
            [a, b, m] => (
                read(a)?,
                read(b)?,
                m.as_u64()
                    .filter(|&n| (2..=cap + 1).contains(&n))
                    .ok_or((27, i))?,
            ),
            _ => return Err((27, i)),
        };
        if step == 0 || modulus != 0 && first.max(step) >= modulus {
            return Err((27, i));
        }
        Ok(Self {
            first,
            step,
            modulus,
        })
    }

    fn at(self, k: u64) -> u64 {
        let x = self.first + self.step * k;
        if self.modulus == 0 {
            x
        } else {
            x % self.modulus
        }
    }
}

pub(super) struct Series<'a> {
    pub(super) count: usize,
    prefix: &'a [Value],
    lanes: Vec<[Lane; 4]>,
    claims: bool,
}

impl<'a> Series<'a> {
    pub(super) fn parse(raw: &'a [Value]) -> R<Option<Self>> {
        Self::for_program(raw, false)
    }

    pub(super) fn for_program(raw: &'a [Value], claims: bool) -> R<Option<Self>> {
        let [op, n, start, cycle] = raw else {
            return Ok(None);
        };
        if op != 3 {
            return Ok(None);
        }
        let count = n
            .as_u64()
            .filter(|n| (1..=MAX_EVENTS as u64).contains(n))
            .ok_or((4, 3))? as usize;
        let prefix = start.as_array().ok_or((27, 3))?;
        let rows = cycle.as_array().ok_or((27, 3))?;
        if claims && rows.len() == count && prefix.is_empty() && count > PERIOD {
            return Ok(Some(Self {
                count,
                prefix: rows,
                lanes: Vec::new(),
                claims,
            }));
        }
        if prefix.len() > START
            || !(1..=PERIOD).contains(&rows.len())
            || prefix.len() + rows.len() > count
        {
            return Err((4, 3));
        }
        let mut lanes = Vec::with_capacity(rows.len());
        let limits = if claims {
            [8, 65535, 65535, 4_000_000_000]
        } else {
            LIMITS
        };
        for (i, row) in rows.iter().enumerate() {
            let at = prefix.len() + i;
            let parts = row.as_array().filter(|v| v.len() == 4).ok_or((27, at))?;
            let mut lane = [Lane::default(); 4];
            for (j, value) in parts.iter().enumerate() {
                lane[j] = Lane::parse(value, j, at, limits[j])?;
            }
            lanes.push(lane);
        }
        Ok(Some(Self {
            count,
            prefix,
            lanes,
            claims,
        }))
    }

    pub(super) fn emit(&self, mut put: impl FnMut(usize, Event) -> R<()>) -> R<()> {
        for i in 0..self.count {
            let e = if let Some(row) = self.prefix.get(i) {
                event(row, i)?
            } else {
                let j = i - self.prefix.len();
                let width = self.lanes.len();
                self.lanes[j % width].map(|x| x.at((j / width) as u64))
            };
            if self.claims {
                if !super::post::valid_claim(e) {
                    return Err((27, i));
                }
            } else if !valid(e) {
                return Err((27, i));
            }
            put(i, e)?;
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Default)]
struct Delta {
    first: u64,
    last: u64,
    high: u64,
    rise: Option<u64>,
    fall: Option<u64>,
}

impl Delta {
    fn feed(&mut self, x: u64) -> bool {
        let delta = self.last.abs_diff(x);
        let slot = if x >= self.last {
            &mut self.rise
        } else {
            &mut self.fall
        };
        self.last = x;
        self.high = self.high.max(x);
        *slot.get_or_insert(delta) == delta
    }

    fn encode(self, cap: u64) -> Option<Value> {
        let step = self.rise?;
        Some(match (step, self.fall) {
            (0, None) => json!(self.first),
            (0, _) => return None,
            (_, None) => json!([self.first, step]),
            (_, Some(d)) if step + d <= cap + 1 && self.high < step + d => {
                json!([self.first, step, step + d])
            }
            _ => return None,
        })
    }
}

pub(super) fn stride(ids: &[u16]) -> Option<(u16, u16, u32)> {
    let (&id, rest) = ids.split_first()?;
    let first = u64::from(id);
    let mut d = Delta {
        first,
        last: first,
        high: first,
        ..Default::default()
    };
    if !rest.iter().all(|&v| d.feed(v.into())) {
        return None;
    }
    let (step, modulus) = match (d.rise, d.fall) {
        (Some(s), None) => (s, 0),
        (Some(s), Some(f)) if s + f <= 65536 && d.high < s + f => (s, s + f),
        (None, Some(f)) => (65536 - f, 65536),
        _ => return None,
    };
    Some((id, step as u16, modulus as u32))
}

fn infer<T>(
    rows: &[T],
    width: usize,
    budget: &mut usize,
    read: impl Fn(&T, usize) -> R<Event>,
) -> Option<Value> {
    let mut lanes = Vec::with_capacity(width);
    for (i, row) in rows.iter().enumerate() {
        *budget = budget.checked_sub(1)?;
        let values = read(row, i).ok()?;
        if i < width {
            lanes.push(values.map(|x| Delta {
                first: x,
                last: x,
                high: x,
                ..Default::default()
            }));
        } else {
            let lane = &mut lanes[i % width];
            if values[0] != lane[0].first
                || !lane[1..]
                    .iter_mut()
                    .zip(&values[1..])
                    .all(|(d, &x)| d.feed(x))
            {
                return None;
            }
        }
    }
    let mut cycle = Vec::with_capacity(width);
    for [op, a, b, n] in lanes {
        cycle.push(json!([
            op.first,
            a.encode(LIMITS[1])?,
            b.encode(LIMITS[2])?,
            n.encode(if op.first == 8 {
                4_000_000_000
            } else {
                LIMITS[3]
            })?
        ]));
    }
    Some(Value::Array(cycle))
}

pub(crate) fn plan(raw: &Value) -> R<Value> {
    let rows = raw.as_array().ok_or((27, 2))?;
    let (bytes, program) = fit(rows, false, event)?;
    Ok(program.unwrap_or_else(|| {
        Value::Array(vec![
            json!(64),
            json!([rows.len(), 0, 0, bytes, bytes]),
            raw.clone(),
        ])
    }))
}

pub(super) fn fit<T>(
    rows: &[T],
    claims: bool,
    read: impl Fn(&T, usize) -> R<Event> + Copy,
) -> R<(usize, Option<Value>)> {
    let n = rows.len();
    if !(1..=MAX_EVENTS).contains(&n) {
        return Err((4, 2));
    }
    let mut bytes = 1;
    for (i, row) in rows.iter().enumerate() {
        let e = read(row, i)?;
        if !(if claims {
            super::post::valid_claim(e)
        } else {
            valid(e)
        }) {
            return Err((27, i));
        }
        bytes += 6 + e
            .map(|x| x.max(1).ilog10() as usize + 1)
            .iter()
            .sum::<usize>();
    }
    let mut best = (bytes, 0, 0, None);
    let mut budget = 4096 + n * 12;
    'search: for offset in 0..=START.min(n) {
        for width in 1..=PERIOD.min((n - offset) / 3) {
            if budget == 0 {
                break 'search;
            }
            let Some(cycle) = infer(&rows[offset..], width, &mut budget, read) else {
                continue;
            };
            let prefix = rows[..offset]
                .iter()
                .enumerate()
                .map(|(i, row)| read(row, i))
                .collect::<R<Vec<_>>>()?;
            let program = json!([3, n, prefix, cycle]);
            let size = serde_json::to_vec(&program).map_err(|_| (11, 0))?.len();
            if size < best.0 {
                best = (size, offset, width, Some(program));
                break 'search;
            }
        }
    }
    let (cost, start, period, program) = best;
    if let Some(p) = &program {
        Series::for_program(p.as_array().ok_or((31, 0))?, claims)?
            .ok_or((31, 0))?
            .emit(|i, e| {
                if e == read(&rows[i], i)? {
                    Ok(())
                } else {
                    Err((31, i))
                }
            })?;
    }
    Ok((
        bytes,
        program.map(|p| Value::Array(vec![json!(64), json!([n, start, period, bytes, cost]), p])),
    ))
}
