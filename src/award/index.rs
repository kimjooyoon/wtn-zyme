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

struct Slots<'a> {
    history: &'a [[u64; 4]],
    rows: &'a [[u64; 7]],
    first: [[u8; 128]; 3],
    link: [[u8; 128]; 3],
    uses: [u8; 129],
}

const _: () = assert!(std::mem::size_of::<Slots<'_>>() <= 936);

impl Slots<'_> {
    #[inline(always)]
    fn bucket(key: u64) -> usize {
        (key.wrapping_mul(0x9e3779b97f4a7c15) >> 57) as usize
    }

    #[inline(always)]
    fn find<const C: usize>(&self, key: u64) -> Option<u8> {
        let mut tag = self.first[C][Self::bucket(key)];
        for _ in 0..6 {
            if tag == 0 {
                return Some(0);
            }
            let j = tag as usize - 1;
            let value = if j < N {
                self.history[j][C]
            } else {
                self.rows[j - N][C]
            };
            if value == key {
                return Some(tag);
            }
            tag = self.link[C][j];
        }
        (tag == 0).then_some(0)
    }

    #[inline(always)]
    fn push<const C: usize>(&mut self, key: u64, tag: u8) {
        let bucket = Self::bucket(key);
        self.link[C][tag as usize - 1] = self.first[C][bucket];
        self.first[C][bucket] = tag;
    }

    #[inline(always)]
    fn retain(&mut self, row: &[u64], tag: u8, author: u8) {
        self.push::<0>(row[0], tag);
        self.push::<1>(row[1], tag);
        if author == 0 {
            self.push::<2>(row[2], tag);
            self.uses[tag as usize] = 1;
        } else {
            self.uses[author as usize] += 1;
        }
    }
}

impl Discovery {
    pub fn order_indexed(
        history: &[[u64; 4]],
        budget: [u64; 5],
        rows: &[[u64; 7]],
    ) -> R<([u8; N], [u64; 3])> {
        if let Some(result) = indexed(history, budget, rows) {
            return Ok(result);
        }
        Self::order(history, budget, rows)
    }
}

#[inline(never)]
fn indexed(
    history: &[[u64; 4]],
    budget: [u64; 5],
    rows: &[[u64; 7]],
) -> Option<([u8; N], [u64; 3])> {
    if !(1..=N).contains(&rows.len()) || history.len() > N {
        return None;
    }
    let mut book = Slots {
        history,
        rows,
        first: [[0; 128]; 3],
        link: [[0; 128]; 3],
        uses: [0; 129],
    };
    let mut spent = 0u64;
    for (i, h) in history.iter().enumerate() {
        if h[..3].contains(&0) || book.find::<0>(h[0])? != 0 || book.find::<1>(h[1])? != 0 {
            return None;
        }
        spent = spent.checked_add(h[3])?;
        book.retain(h, (i + 1) as u8, book.find::<2>(h[2])?);
    }
    let mut n = history.len();
    let mut row = [0; 16];
    row[7..12].copy_from_slice(&budget);
    let mut codes = [0u8; N];
    let mut amounts = [0u64; 3];
    for (i, r) in rows.iter().enumerate() {
        if r[6] > 127 {
            return None;
        }
        row[..7].copy_from_slice(r);
        row[12] = u64::from(book.find::<0>(r[0])? != 0 || book.find::<1>(r[1])? != 0);
        row[13] = n as u64;
        row[14] = spent;
        let author = if n == N { 0 } else { book.find::<2>(r[2])? };
        row[15] = book.uses[author as usize] as u64;
        let [code, gross, fee, net] = project::project(&row)?;
        codes[i] = code as u8;
        if code == 3 {
            if n == N {
                return None;
            }
            spent = spent.checked_add(gross)?;
            book.retain(r, (i + N + 1) as u8, author);
            n += 1;
            for (total, delta) in amounts.iter_mut().zip([gross, fee, net]) {
                *total = total.checked_add(delta)?;
            }
        }
    }
    Some((codes, amounts))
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

mod schedule;
pub(super) use schedule::schedule;

fn requests<'a>(
    requests: &Value,
    input: &'a mut [[u64; 7]; N],
    at: usize,
) -> R<&'a mut [[u64; 7]]> {
    let rows = requests.as_array().ok_or((27, at))?;
    if !(1..=N).contains(&rows.len()) {
        return Err((4, rows.len()));
    }
    for (i, (row, out)) in rows.iter().zip(input.iter_mut()).enumerate() {
        read(row, out, i)?;
    }
    Ok(&mut input[..rows.len()])
}

fn digits(codes: &[u8]) -> String {
    codes.iter().map(|&c| char::from(b'0' + c)).collect()
}

pub(super) fn forecast(budget: &Value, prior: &Value, rows: &Value) -> R<Value> {
    let mut scope = [0; 5];
    read(budget, &mut scope, 0)?;
    let mut base = [[0; 4]; N];
    let n = history(prior, &mut base, 1)?;
    let mut input = [[0; 7]; N];
    let rows = requests(rows, &mut input, 2)?;
    let (codes, [gross, fee, net]) = Discovery::order(&base[..n], scope, rows)?;
    let digits = digits(&codes[..rows.len()]);
    Ok(json!(["synthetic", digits, gross, fee, net, false]))
}
