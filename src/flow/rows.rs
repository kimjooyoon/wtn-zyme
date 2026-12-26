pub enum Row {
    Event(Event),
    Wide(Vec<u64>),
}
impl AsRef<[u64]> for Row {
    fn as_ref(&self) -> &[u64] {
        match self {
            Row::Event(v) => v,
            Row::Wide(v) => v,
        }
    }
}

impl Flow {
    fn input(&self, rows: &Value) -> R<Vec<Row>> {
        let a = array(rows, 1)?;
        if !(1..=MAX_EVENTS).contains(&a.len())
            || a.len() * self.width > 1048576
            || (self.view < 2
                && a.len()
                    * (if self.mask == 0 {
                        self.program.size().1
                    } else {
                        16
                    })
                    > 1048576)
        {
            return Err((4, a.len()));
        }
        a.iter()
            .enumerate()
            .map(|(i, row)| {
                if self.width == 4 {
                    crate::book::event(row, i).map(Row::Event)
                } else {
                    numbers(row, self.width).map(Row::Wide).map_err(|_| (25, i))
                }
            })
            .collect()
    }
    fn output(&self, id: u8, rows: &Value) -> R<Value> {
        self.output_rows(id, &self.input(rows)?)
    }
    fn output_rows(&self, id: u8, rows: &[Row]) -> R<Value> {
        let mut log = vec![];
        let result = self.execute(id, rows.iter().map(Ok), |i, e, r| {
            log.push(json!([i, e, r]));
            Ok(())
        })?;
        Ok(json!([
            41,
            result.state,
            result.last,
            result.consumed,
            result.emitted,
            log,
            id
        ]))
    }
    pub(super) fn bind(bank: &Bank, spec: &Value) -> R<Value> {
        let (f, pack) = Self::build(bank, spec)?;
        let graph = json!([
            1,
            [f.width, f.seed.len(), f.mask, f.view],
            f.program.expand()?.graph(),
            f.strategies(),
            f.select()
        ]);
        Ok(json!([39, hash(&pack), pack, graph]))
    }
    pub(super) fn call(bank: &Bank, spec: &Value, rows: &Value) -> R<Value> {
        let f = Self::execution(bank, spec)?;
        f.output(f.select(), rows)
    }
    pub(super) fn apply(
        bank: Option<&Bank>,
        key: &Value,
        package: &Value,
        id: &Value,
        rows: &Value,
    ) -> R<Value> {
        let flow = match bank {
            Some(b) => Self::registered(b, key, package)?,
            None => Self::restore(key, package)?,
        };
        flow.output(byte(id, 3)?, rows)
    }
}

impl Flow {
    fn timed(&self, id: u8, rows: &[Row]) -> R<u64> {
        use std::{hint::black_box, time::Instant};
        let start = Instant::now();
        let result = self.execute(id, rows.iter().map(Ok), |i, e, r| {
            black_box((i, e, r));
            Ok(())
        })?;
        black_box(result);
        Ok((start.elapsed().as_nanos() as u64).max(1))
    }
    pub(super) fn tune(
        bank: &Bank,
        spec: &Value,
        input: &Value,
        objective: &Value,
        run: bool,
    ) -> R<Value> {
        let objective = byte(objective, 3)?;
        if objective > 2 {
            return Err((27, 3));
        }
        let (f, package) = Self::build(bank, spec)?;
        let rows = f.input(input)?;
        if rows.len() * f.program.size().0 > 1 << 21 {
            return Err((4, rows.len()));
        }
        let split = (rows.len() * 3 / 4).max(1);
        let train = &rows[..split];
        let (reference, base) = f.reference(&rows)?;
        let digest = compare::trace_hash(&reference);
        let mut variants = vec![(0u8, base, [0u64; 5])];
        let mut rejected = vec![];
        for id in f.strategies().into_iter().skip(1) {
            match f.compare(id, &rows, &reference) {
                Ok((None, mem)) => variants.push((id, mem, [0; 5])),
                Ok((Some(compare::Mismatch(i, expected, actual)), _)) => {
                    rejected.push(json!([id, i, expected, actual]))
                }
                Err((e, i)) => rejected.push(json!([id, -1, e, i])),
            }
        }
        drop(reference);
        let count = variants.len();
        for round in 0..5 {
            for i in 0..count {
                let (id, _, times) = &mut variants[(i + round) % count];
                times[round] = f.timed(*id, train)?;
            }
        }
        let mut evidence = vec![];
        let mut ranking = vec![];
        for (id, mem, times) in variants {
            let mut sorted = times;
            sorted.sort_unstable();
            let ns = sorted[2];
            let cost = match objective {
                0 => ns as u128 * mem as u128,
                1 => ns as u128,
                _ => mem as u128,
            };
            ranking.push((cost, ns, mem, id));
            evidence.push(json!([id, mem, times, ns]))
        }
        let id = ranking.into_iter().min().unwrap().3;
        let full = [f.timed(0, &rows)?, f.timed(id, &rows)?];
        let output = if run {
            f.output_rows(id, &rows)?
        } else {
            Value::Null
        };
        Ok(json!([
            if run { 43 } else { 42 },
            hash(&package),
            package,
            id,
            [objective, split, digest, evidence, rejected, full],
            output
        ]))
    }
}
