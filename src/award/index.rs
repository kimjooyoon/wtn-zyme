use super::{DISCOVERY, OnceLock, Plan, R, Value, compile, json, project, read};

const N: usize = 64;
type Column = [u64; N];

pub struct Discovery {
    keys: [Column; 3],
    spent: u64,
    len: u8,
    packed: [bool; 3],
}

const _: () = assert!(std::mem::size_of::<Discovery>() <= 1552);

fn compress(data: &mut Column, n: usize) -> bool {
    let values = &data[..n];
    let Some(&base) = values.iter().min() else {
        return false;
    };
    let mut mask = 0u64;
    for &key in values {
        let shift = key - base;
        if shift >= 64 {
            return false;
        }
        mask |= 1 << shift;
    }
    if mask.count_ones() as usize != n {
        return false;
    }
    data[0] = base;
    data[1] = mask;
    true
}

#[inline(always)]
fn contains(data: &Column, key: u64) -> u64 {
    let shift = key.wrapping_sub(data[0]);
    (data[1].wrapping_shr(shift as u32) & 1) & u64::from(shift < 64)
}

impl Discovery {
    fn load(history: &[[u64; 4]]) -> R<Self> {
        if history.len() > N {
            return Err((4, history.len()));
        }
        let mut d = Self {
            keys: [[0; N]; 3],
            spent: 0,
            len: 0,
            packed: [false; 3],
        };
        for (i, &[need, event, author, gross]) in history.iter().enumerate() {
            if need == 0
                || event == 0
                || author == 0
                || d.keys[0][..i].contains(&need)
                || d.keys[1][..i].contains(&event)
            {
                return Err((27, i));
            }
            d.append([need, event, author], gross)?;
        }
        Ok(d)
    }

    fn append(&mut self, ids: [u64; 3], gross: u64) -> R<()> {
        let i = self.len as usize;
        if i >= N || self.packed != [false; 3] {
            return Err((31, i));
        }
        self.spent = self.spent.checked_add(gross).ok_or((7, i))?;
        for (column, id) in self.keys.iter_mut().zip(ids) {
            column[i] = id;
        }
        self.len += 1;
        Ok(())
    }

    pub fn prepare(history: &[[u64; 4]]) -> R<Self> {
        let mut d = Self::load(history)?;
        if history.len() >= 4 {
            for (packed, column) in d.packed.iter_mut().zip(&mut d.keys) {
                *packed = compress(column, history.len());
            }
        }
        Ok(d)
    }

    #[inline(always)]
    fn bind(&self, input: [u64; 12]) -> R<[u64; 16]> {
        if input[6] > 127 {
            return Err((27, 6));
        }
        let mut row = [0u64; 16];
        row[..12].copy_from_slice(&input);
        let n = self.len as usize;
        row[13] = self.len as u64;
        row[14] = self.spent;
        if n != 0 {
            let prior = |i: usize| {
                if self.packed[i] {
                    contains(&self.keys[i], input[i])
                } else {
                    self.keys[i][..n]
                        .iter()
                        .fold(0, |found, &v| found | u64::from(v == input[i]))
                }
            };
            row[12] = prior(0) | prior(1);
            if n < N {
                row[15] = if self.packed[2] {
                    contains(&self.keys[2], input[2])
                } else {
                    self.keys[2][..n].iter().filter(|&&a| a == input[2]).count() as u64
                };
            }
        }
        Ok(row)
    }

    pub fn order(
        history: &[[u64; 4]],
        budget: [u64; 5],
        rows: &[[u64; 7]],
    ) -> R<([u8; N], [u64; 3])> {
        if !(1..=N).contains(&rows.len()) {
            return Err((4, rows.len()));
        }
        let mut book = Self::load(history)?;
        let mut input = [0; 12];
        input[7..].copy_from_slice(&budget);
        let mut codes = [0u8; N];
        let mut amounts = [0u64; 3];
        for (i, request) in rows.iter().enumerate() {
            input[..7].copy_from_slice(request);
            let [code, gross, fee, net] = book.check(input)?;
            codes[i] = code as u8;
            if code == 3 {
                book.append([input[0], input[1], input[2]], gross)?;
                for (total, delta) in amounts.iter_mut().zip([gross, fee, net]) {
                    *total = total.checked_add(delta).ok_or((7, i))?;
                }
            }
        }
        Ok((codes, amounts))
    }

    #[inline(always)]
    pub fn check(&self, input: [u64; 12]) -> R<[u64; 4]> {
        project::project(&self.bind(input)?).ok_or((7, 0))
    }

    pub fn interpreted(history: &[[u64; 4]]) -> R<impl FnMut([u64; 12]) -> R<[u64; 4]> + 'static> {
        let prepared = Self::prepare(history)?;
        static PLAN: OnceLock<R<Plan>> = OnceLock::new();
        let mut kernel = PLAN
            .get_or_init(|| compile(DISCOVERY))
            .as_ref()
            .map_err(|e| *e)?
            .kernel()?;
        Ok(move |input| {
            kernel
                .apply(&prepared.bind(input)?)?
                .try_into()
                .map_err(|_| (31, 0))
        })
    }
}

pub(super) fn history(rows: &Value, prior: &mut [[u64; 4]; N], at: usize) -> R<usize> {
    let rows = rows.as_array().ok_or((27, at))?;
    if rows.len() > N {
        return Err((4, rows.len()));
    }
    for (i, (row, out)) in rows.iter().zip(prior).enumerate() {
        read(row, out, i)?;
    }
    Ok(rows.len())
}

pub(super) fn forecast(budget: &Value, prior: &Value, requests: &Value) -> R<Value> {
    let mut scope = [0; 5];
    read(budget, &mut scope, 0)?;
    let mut base = [[0; 4]; N];
    let n = history(prior, &mut base, 1)?;
    let rows = requests.as_array().ok_or((27, 2))?;
    if !(1..=N).contains(&rows.len()) {
        return Err((4, rows.len()));
    }
    let mut input = [[0; 7]; N];
    for (i, (row, out)) in rows.iter().zip(&mut input).enumerate() {
        read(row, out, i)?;
    }
    let (codes, [gross, fee, net]) = Discovery::order(&base[..n], scope, &input[..rows.len()])?;
    let digits = codes[..rows.len()]
        .iter()
        .map(|&c| char::from(b'0' + c))
        .collect::<String>();
    Ok(json!(["synthetic", digits, gross, fee, net, false]))
}
