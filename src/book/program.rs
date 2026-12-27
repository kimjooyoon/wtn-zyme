use super::{Event, MAX_EVENTS, R, Value, held, json, period, post, series::Series};

#[cfg(test)]
mod retained;

pub const MAX_FRAME: usize = 65536;
type Query = (u16, Option<u16>);
pub type Grant = [u64; 10];

struct Need(Grant);

pub(super) fn covers_claims(mut words: Grant, grant: &Grant) -> bool {
    words[5] = 65536;
    Need(words).missing(grant) == Ok(0)
}

impl Need {
    fn new() -> Self {
        Self([1, 65536, 0, 65536, 0, 65536, 0, 0, 0, 0])
    }

    fn cover(&mut self, low: usize, id: u64) {
        self.0[low] = self.0[low].min(id);
        self.0[low + 1] = self.0[low + 1].max(id);
    }

    fn write(&mut self, [op, who, arg, n]: Event) {
        self.0[0] |= 1 << op;
        self.cover(1, who);
        match op {
            5 | 6 | 8 => self.cover(3, arg),
            7 => self.cover(5, arg),
            _ => (),
        }
        self.0[7] += n;
        self.0[8] = self.0[8].max(n);
        self.0[9] += 1;
    }

    fn words(&self) -> Grant {
        let mut words = self.0;
        for i in [3, 5] {
            if words[i] == 65536 {
                words[i] = 0;
            }
        }
        words
    }

    fn missing(&self, grant: &Grant) -> R<u16> {
        if grant[0] > 511
            || [1, 3, 5]
                .into_iter()
                .any(|i| grant[i] > grant[i + 1] || grant[i + 1] > 65535)
        {
            return Err((18, 5));
        }
        let mut bits = u16::from(self.0[0] & !grant[0] != 0);
        for i in [1, 3, 5] {
            if self.0[i] != 65536 {
                bits |= u16::from(grant[i] > self.0[i]) << i;
                bits |= u16::from(grant[i + 1] < self.0[i + 1]) << (i + 1);
            }
        }
        for i in [7, 8, 9] {
            bits |= u16::from(grant[i] < self.0[i]) << i;
        }
        Ok(bits)
    }
}

#[derive(Default)]
pub struct Targets(Vec<u64>);

impl Targets {
    pub fn include(&mut self, [op, actor, recipient, _]: Event, i: usize) -> R<()> {
        let id = u16::try_from(match op {
            2 | 3 => actor,
            7 => recipient,
            _ => return Ok(()),
        })
        .map_err(|_| (27, i))? as usize;
        let chunk = id / 64;
        if chunk >= self.0.len() {
            self.0.resize((chunk + 1).next_power_of_two(), 0);
        }
        self.0[chunk] |= 1 << (id % 64);
        Ok(())
    }

    pub fn into_words(self) -> Vec<u64> {
        self.0
    }
}

pub struct Program {
    rows: String,
    pattern: Vec<Query>,
    sizes: [u64; 5],
    digest: [u8; 32],
    need: Need,
    targets: Targets,
    claims: Vec<(u16, u16, u32)>,
}

impl Program {
    pub fn open(pin: &[u8; 32], tag: &[u8; 32], frame: &[u8]) -> R<Self> {
        Self::decode(78, pin, tag, frame)
    }

    pub fn open_retained(pin: &[u8; 32], tag: &[u8; 32], frame: &[u8]) -> R<Self> {
        Self::decode(101, pin, tag, frame)
    }

    pub fn open_claims(pin: &[u8; 32], tag: &[u8; 32], frame: &[u8]) -> R<Self> {
        Self::decode(80, pin, tag, frame)
    }

    pub fn claims(&self) -> impl ExactSizeIterator<Item = Event> + '_ {
        self.claims
            .iter()
            .map(|&(who, id, n)| [8, who.into(), id.into(), n.into()])
    }

    fn decode(mode: u8, pin: &[u8; 32], tag: &[u8; 32], frame: &[u8]) -> R<Self> {
        if frame.len() > MAX_FRAME {
            return Err((4, 0));
        }
        let pair: [Value; 2] = serde_json::from_slice(frame).map_err(|_| (13, 0))?;
        if serde_json::to_vec(&pair).map_err(|_| (13, 0))? != frame {
            return Err((27, 0));
        }
        let (chosen, program) = Self::build(mode, pin, frame, &pair[0], &pair[1], true)?;
        if chosen != mode || &program.digest != tag {
            return Err((31, 0));
        }
        Ok(program)
    }

    pub fn pattern(&self) -> &[Query] {
        &self.pattern
    }

    pub fn covers(&self, grant: &Grant) -> bool {
        self.need.missing(grant) == Ok(0)
    }

    pub fn into_batch(
        self,
    ) -> (
        String,
        usize,
        Vec<u64>,
        impl ExactSizeIterator<Item = Query>,
    ) {
        let pattern = self.pattern;
        let ids = (0..self.sizes[2] as usize).map(move |i| pattern[i % pattern.len()]);
        (
            self.rows,
            self.sizes[0] as usize,
            self.targets.into_words(),
            ids,
        )
    }

    pub fn into_parts(self) -> (String, impl ExactSizeIterator<Item = Query>) {
        let (rows, _, _, ids) = self.into_batch();
        (rows, ids)
    }

    fn build(
        mode: u8,
        pin: &[u8; 32],
        frame: &[u8],
        events: &Value,
        queries: &Value,
        keep: bool,
    ) -> R<(u8, Self)> {
        let writes =
            Series::for_program(events.as_array().ok_or((27, 3))?, mode == 80)?.ok_or((27, 3))?;
        let Some([kind, total, cycle]) = queries.as_array().map(Vec::as_slice) else {
            return Err((27, 4));
        };
        if kind != 2 {
            return Err((27, 4));
        }
        let count = total
            .as_u64()
            .filter(|n| (1..=MAX_EVENTS as u64).contains(n))
            .ok_or((4, 4))? as usize;
        let cycle = cycle
            .as_array()
            .filter(|v| (1..=count).contains(&v.len()))
            .ok_or((4, 4))?;
        let mode = if mode == 101 && !period::selects(count, cycle.len()) {
            78
        } else {
            mode
        };
        let mut h = post::Binding::new(mode, pin, &(frame.len() as u32).to_le_bytes());
        h.extend(frame);
        let mut rows = String::with_capacity(if keep { 16 * writes.count } else { 4096 });
        let mut need = Need::new();
        let mut targets = Targets::default();
        let mut claims = Vec::with_capacity(if keep && mode == 80 { writes.count } else { 0 });
        let mut seen = if mode == 80 {
            vec![0_u64; 1024]
        } else {
            Vec::new()
        };
        let mut cut = 0;
        writes.emit(|i, event| {
            if mode == 80 {
                let [_, who, id, n] = event;
                post::claim_statement(&mut rows, event).ok_or((27, i))?;
                let group = &mut seen[id as usize / 64];
                let bit = 1_u64 << (id % 64);
                if *group & bit != 0 {
                    return Err((27, i));
                }
                *group |= bit;
                if keep {
                    claims.push((who as u16, id as u16, n as u32));
                }
            } else {
                post::statement(&mut rows, event).ok_or((27, i))?;
            }
            rows.push('\n');
            need.write(event);
            if keep {
                targets.include(event, i)?;
            }
            if !keep && rows.len() >= 4032 {
                h.extend(rows.as_bytes());
                cut += rows.len();
                rows.clear();
            }
            Ok(())
        })?;
        h.extend(rows.as_bytes());
        cut += rows.len();
        let mut pattern = Vec::with_capacity(if keep { cycle.len() } else { 0 });
        let mut block = String::with_capacity(14 * cycle.len());
        let mut tail = 0;
        for (i, row) in cycle.iter().enumerate() {
            let q = held::query(row, i)?;
            post::question(&mut block, q).map_err(|_| (11, i))?;
            need.cover(1, q.0.into());
            if keep {
                pattern.push(q);
            }
            if i + 1 == count % cycle.len() {
                tail = block.len();
            }
        }
        let copies = count / cycle.len();
        for _ in 0..copies {
            h.extend(block.as_bytes());
        }
        h.extend(&block.as_bytes()[..tail]);
        let bytes = cut + copies * block.len() + tail;
        let program = Self {
            rows,
            pattern,
            digest: h.finish(),
            sizes: [need.0[9], need.0[7], count as u64, cut as u64, bytes as u64],
            need,
            targets,
            claims,
        };
        Ok((mode, program))
    }
}

pub(super) fn lower(
    mode: u8,
    rev: &Value,
    pin: &[u8; 32],
    events: &Value,
    queries: &Value,
    preview: Option<&Value>,
) -> R<Value> {
    let frame = serde_json::to_string(&[events, queries]).map_err(|_| (13, 0))?;
    if frame.len() > MAX_FRAME {
        return Err((4, 0));
    }
    let (chosen, p) = Program::build(mode, pin, frame.as_bytes(), events, queries, false)?;
    let mut rows = vec![
        json!(64),
        json!([chosen, 3, rev, hex::encode(p.digest)]),
        json!(p.sizes),
    ];
    if let Some(grant) = preview {
        rows.push(json!(p.need.words()));
        rows.push(if grant.is_null() {
            Value::Null
        } else {
            let grant = <Grant as serde::Deserialize>::deserialize(grant).map_err(|_| (27, 5))?;
            json!(p.need.missing(&grant)?)
        });
    } else {
        rows.push(Value::String(frame));
    }
    Ok(Value::Array(rows))
}
