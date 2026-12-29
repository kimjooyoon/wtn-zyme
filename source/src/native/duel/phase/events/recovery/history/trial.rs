use super::*;
use std::time::Instant;
use wtn_zyme::book::fused::history::WIRE;

pub(super) struct Trial<'a> {
    case: &'a Case,
    pub(super) ends: Vec<usize>,
    ids: Vec<usize>,
    sizes: [usize; 4],
    key: String,
    op: u8,
    query: Vec<Vec<u8>>,
    positions: Option<usize>,
    frame: Vec<u8>,
    pub(super) prep: u64,
}

impl<'a> Trial<'a> {
    pub(super) fn new(case: &'a Case, series: Series, index: usize) -> Result<Self> {
        let n = case.singles.len();
        let plan: Value = serde_json::from_slice(&case.joined.plan)?;
        let ends = (0..n)
            .map(|i| {
                let row = &plan[2][i];
                let start = row[0].as_u64().ok_or("history_start")?;
                let len = row[1].as_u64().ok_or("history_len")?;
                Ok(usize::try_from(
                    start.checked_add(len).ok_or("history_offset")?,
                )?)
            })
            .collect::<Result<Vec<_>>>()?;
        check(ends.last() == Some(&case.ledger.len()), "history_extent")?;
        check((3..=16).contains(&n), "history_domains")?;
        let picked = series.op == pick::OP;
        let ids = match (picked, index) {
            (false, _) => (0..n).collect::<Vec<_>>(),
            (true, 1) => vec![n - 1],
            (true, 2) => vec![n / 2],
            (true, 3) => (0..n).step_by(2).collect(),
            (true, 4) => (1..n - 1).collect(),
            (true, _) => vec![0, n - 1],
        };
        let ends = ids.iter().map(|&i| ends[i]).collect();
        let mut a = Agent::open(None).map_err(|_| "history_agent")?;
        let ticket = json!([64, 117, case.joined.key, plan, false]);
        let (selector, query, positions) = if matches!(series.key, resume::KEY | join::KEY) {
            resume::inputs(&case.windows, n)?
        } else {
            check(case.windows.is_empty(), "unexpected_window")?;
            let q = QUERIES
                .map(|q| format!("{q} c8 c7 c6 c5 c4 c3 c2 c1 c0\n"))
                .join("")
                .into_bytes();
            (json!([7, [[8, -1, 9, 1]]]), vec![q], None)
        };
        let request = if picked {
            json!([64, pick::OP, ticket, selector, ids, 2 * pick::WIRE])
        } else {
            json!([64, OP, ticket, selector, 2 * WIRE])
        };
        let start = Instant::now();
        let v = a.request(&request).map_err(|_| "history_compile")?;
        let frame = hex::decode(v[4].as_str().ok_or("history_wire")?)?;
        let prep = start.elapsed().as_nanos().try_into()?;
        let (key, shape) = if picked {
            let bits = ids
                .iter()
                .fold(0u16, |mask, i| mask | (1 << i))
                .to_le_bytes();
            let width = n.div_ceil(8);
            let mask = &bits[..width];
            let mut grant = b"zyme.event.pick.1\0".to_vec();
            grant.extend(hex::decode(&case.joined.key)?);
            grant.extend((n as u16).to_le_bytes());
            grant.extend(mask);
            check(frame.get(36..36 + width) == Some(mask), "history_mask")?;
            (
                hash(&grant),
                json!([n, ids.len(), 9 * n, 7, [0, 8], 0, width, frame.len()]),
            )
        } else if let Some(budget) = positions {
            (
                case.joined.key.clone(),
                json!([n, budget, 1, [0, 9], frame.len()]),
            )
        } else {
            (
                case.joined.key.clone(),
                json!([n, 9 * n, 7, [0, 8], frame.len()]),
            )
        };
        check(
            v == json!([
                64,
                if picked { pick::OP } else { OP },
                key,
                shape,
                v[4],
                false
            ]),
            "history_output",
        )?;
        let mut sizes = [0; 4];
        if picked {
            let short = json!([64, pick::PREFIX, case.joined.key, n, ids, 0]);
            let prefix = a.request(&short).map_err(|_| "pick_prefix")?;
            let head = hex::decode(&key)?.try_into().map_err(|_| "pick_digest")?;
            let mut assembled =
                pick::release(&short, &head, pick::PREFIX_MAX).map_err(|_| "pick_release")?;
            check(
                prefix[2] == v[2] && prefix[4].is_null() && prefix[3][4] == assembled.len(),
                "pick_key",
            )?;
            let base = a
                .request(&json!([64, OP, ticket, selector, 2 * WIRE]))
                .map_err(|_| "pick_base")?;
            let original = hex::decode(base[4].as_str().ok_or("pick_hex")?)?;
            sizes = [
                serde_json::to_vec(&request)?.len(),
                serde_json::to_vec(&short)?.len(),
                assembled.len(),
                original.len(),
            ];
            assembled.extend(original);
            check(
                assembled == frame && sizes[1] < sizes[0],
                "pick_equivalence",
            )?;
        }
        let (frame, prep) = if series.key == join::KEY {
            let data = join::archive(&mut a, case, &selector)?;
            let now = Instant::now();
            let canonical = join::release(&data, n, &key)?;
            let elapsed = now.elapsed().as_nanos().try_into()?;
            check(canonical == frame, "join_bytes")?;
            sizes = [
                n,
                data.len(),
                canonical.len(),
                positions.ok_or("join_scope")?,
            ];
            (data, elapsed)
        } else {
            (frame, prep)
        };
        Ok(Self {
            ids,
            sizes,
            key,
            op: series.op,
            case,
            ends,
            query,
            positions,
            frame,
            prep,
        })
    }

    pub(super) fn expected(&self) -> Vec<u8> {
        self.ids
            .iter()
            .flat_map(|&i| self.case.views[i].iter().copied())
            .collect()
    }

    pub(super) fn spec(&self) -> Value {
        let queries = self.query.concat();
        let mut row = json!([
            hash(&self.case.ledger),
            self.key,
            hash(&queries),
            hash(&self.frame),
            [
                self.ends.len(),
                self.ends.iter().sum::<usize>(),
                self.case.ledger.len(),
                if self.positions.is_some() {
                    queries.len()
                } else {
                    queries.len() * self.ends.len()
                },
                self.frame.len()
            ]
        ]);
        if self.op == join::ARM.op {
            row.as_array_mut().unwrap().push(json!(self.sizes));
        }
        if self.op == pick::OP {
            row.as_array_mut()
                .unwrap()
                .push(json!([self.case.joined.key, self.ids, self.sizes]));
        }
        row
    }

    pub(super) fn candidate(&self, zy: &Path, meter: &Path, out: &[u8]) -> Result<Point> {
        let dir = launch::fresh(&self.case.ledger)?;
        let mut cmd = Command::new(meter);
        cmd.arg(zy).arg(self.op.to_string()).arg(&dir.0);
        if self.op == join::ARM.op {
            cmd.arg(self.ids.len().to_string());
        }
        cmd.arg(&self.key)
            .arg(hash(&self.case.ledger))
            .arg(self.case.ledger.len().to_string())
            .arg(out.len().to_string());
        if let Some(n) = self.positions {
            cmd.args(["1", "0", "9"]).arg(n.to_string());
        } else {
            cmd.args(["7", "0", "8"]);
        }
        let result = launch::isolated(cmd, &dir.0, &self.frame, out.len())?;
        check(result.stdout == out, "history_candidate")?;
        launch::image(&dir.0, &self.case.ledger)?;
        Ok(result.costs)
    }

    fn original(&self, wt: &Path) -> Result<Vec<Point>> {
        let mut costs = vec![];
        for (&end, &id) in self.ends.iter().zip(&self.ids) {
            let want = &self.case.views[id];
            let prefix = &self.case.ledger[..end];
            let d = launch::fresh(prefix)?;
            let query = &self.query[if self.positions.is_some() { id } else { 0 }];
            let out = launch::measured(wt, 1, &d.0, query, want.len())?;
            check(out.stdout == *want, "history_reference")?;
            launch::image(&d.0, prefix)?;
            costs.push(out.costs);
        }
        Ok(costs)
    }

    pub(super) fn pairs(
        &self,
        wt: &Path,
        zy: &Path,
        meter: &Path,
        want: &[u8],
    ) -> Result<Vec<Pair>> {
        let mut pairs = vec![];
        for i in 0..WARM + PAIRS {
            let order = (i + WARM) % 2;
            let (base, new) = if order == 0 {
                (self.original(wt)?, self.candidate(zy, meter, want)?)
            } else {
                let row = self.candidate(zy, meter, want)?;
                (self.original(wt)?, row)
            };
            if i >= WARM {
                pairs.push((i - WARM, order, base, new))
            }
        }
        Ok(pairs)
    }
}
