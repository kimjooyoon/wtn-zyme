use super::{
    Index, Result, Value,
    cards::Card,
    json,
    limits::primary,
    plan, require,
    score::{Cost, Pair},
};
use crate::native::duel::choice;

pub(crate) const FILE: &str = "wtn-zyme/source/src/advance/repeat/strata.rs";
pub(crate) const PROOF: (&str, &[u8]) = (
    "proof/ledger/replica_strata.smt2",
    include_bytes!("../../../../proof/ledger/replica_strata.smt2"),
);
const _: () = assert!(plan::MIN_PAIRS == 31 && plan::MAX_SPREAD_BP == 300);
const FILTER: [&str; 7] = [
    "match",
    "spread",
    "regression",
    "gain_missing",
    "held",
    "ns",
    "bytes",
];

struct Window {
    ends: [[u64; 2]; 4],
    positions: [[u8; 2]; 4],
}

impl Window {
    fn new(rows: &[[u64; 6]; plan::MIN_PAIRS]) -> Result<Self> {
        require(choice::valid(rows), "strata_order")?;
        let mut ends = std::array::from_fn(|i| [rows[0][i + 2]; 2]);
        let mut positions = [[0u8; 2]; 4];
        for (i, row) in rows.iter().enumerate().skip(1) {
            for (j, &x) in row[2..].iter().enumerate() {
                let side = if x < ends[j][0] {
                    0
                } else if x > ends[j][1] {
                    1
                } else {
                    continue;
                };
                ends[j][side] = x;
                positions[j][side] = i as u8;
            }
        }
        for [lo, hi] in ends {
            choice::spread(lo, hi).ok_or("strata_range")?;
        }
        for j in 0..2 {
            choice::floor_milli(ends[j][0], ends[j + 2][1]).ok_or("strata_ratio")?;
        }
        Ok(Self { ends, positions })
    }

    fn metric(&self, j: usize) -> (u64, u64) {
        (self.ends[j][0], self.ends[j + 2][1])
    }

    fn emit(&self, rows: &mut Vec<Value>) {
        for (i, label) in ["ref_ns", "ref_B", "after_ns", "after_B"]
            .into_iter()
            .enumerate()
        {
            let [lo, hi] = self.ends[i];
            let [a, b] = self.positions[i];
            rows.push(json!([label, lo, a, hi, b, choice::spread(lo, hi)]));
        }
        let floor = [0, 1].map(|i| {
            let (lo, hi) = self.metric(i);
            choice::floor_milli(lo, hi)
        });
        rows.push(json!(["floor_milli_ns_B", floor]));
    }
}

pub(super) struct Section {
    part: &'static str,
    data: [Window; 2],
    identical: bool,
    gain: bool,
}

impl Card {
    pub(super) fn observe(
        &mut self,
        part: &'static str,
        pair: &Pair,
        subject: String,
        gain: bool,
    ) -> Result<()> {
        let data = [Window::new(&pair[0])?, Window::new(&pair[1])?];
        if self.blocked.is_none() {
            self.costs
                .push((part, Cost::evaluate(pair, subject, gain)?));
        }
        self.strata.reserve_exact(1);
        self.strata.push(Section {
            part,
            data,
            identical: pair[0] == pair[1],
            gain,
        });
        Ok(())
    }
}

#[derive(Default, Clone, Copy)]
struct Local {
    spread: bool,
    regression: bool,
    missing: bool,
    excluded: [bool; 2],
    copied: bool,
}

impl Local {
    fn add(&mut self, part: &Section, run: usize) {
        let w = &part.data[run];
        self.copied |= part.identical;
        self.spread |= w
            .ends
            .iter()
            .any(|&[a, b]| choice::spread(a, b).is_some_and(|s| s > plan::MAX_SPREAD_BP));
        let mut improved = false;
        for i in 0..2 {
            let (a, b) = w.metric(i);
            self.regression |= b > a;
            improved |= choice::gain(a, b);
            self.excluded[i] |= primary(part.part) && u128::from(b) * 1000 > u128::from(a);
        }
        self.missing |= part.gain && !improved;
    }

    fn flags(&self) -> [bool; 3] {
        [self.spread, self.regression, self.missing]
    }

    fn select(&self, c: &Card, run: usize) -> [bool; 7] {
        let need =
            !self.copied && c.blocked.is_some() && c.arm[run] && !self.flags().contains(&true);
        [
            need,
            self.spread,
            self.regression,
            self.missing,
            !c.arm[run],
            need && !self.excluded[0],
            need && !self.excluded[1],
        ]
    }
}

impl Card {
    fn local(&self, run: usize) -> Option<Local> {
        self.strata.iter().any(|p| primary(p.part)).then_some(())?;
        let mut x = Local::default();
        for part in &self.strata {
            x.add(part, run);
        }
        Some(x)
    }

    fn line(&self, id: &str, run: usize) -> Value {
        let Some(x) = self.local(run) else {
            return json!([id, null, self.reason()]);
        };
        json!([
            id,
            x.flags(),
            x.excluded,
            self.arm[run],
            x.copied,
            x.select(self, run)[0]
        ])
    }
}

fn side(run: &Value) -> Option<usize> {
    run.as_u64().filter(|&i| i < 2).map(|i| i as usize)
}

impl Index {
    pub(super) fn strata(&self, sets: [&str; 3], args: &[Value]) -> Option<Vec<Value>> {
        let mut out = vec![
            json!(["per_run","fixed_rows","no_pool","no_promotion",{"retry":false,"dispatch":false,"authority":[]}]),
        ];
        if args.is_empty() {
            out.push(json!(["work", ["replicate", "source"]]));
            out.push(json!(["work", ["replicate", "images"]]));
            out.push(json!(["proof", PROOF.0, crate::hash(PROOF.1)]));
            out.push(json!([
                "set",
                "run0",
                "measured",
                "identical_series",
                "excludes_1000x_ns_B",
                FILTER
            ]));
            for (name, cards) in sets.into_iter().zip(&self.series) {
                for run in 0..2 {
                    let mut count = [0usize; FILTER.len()];
                    let mut excluded = [0usize; 2];
                    let (mut n, mut copies) = (0, 0);
                    for c in cards.values() {
                        if let Some(x) = c.local(run) {
                            n += 1;
                            copies += usize::from(x.copied);
                            for (v, b) in count.iter_mut().zip(x.select(c, run)) {
                                *v += usize::from(b)
                            }
                            for (v, b) in excluded.iter_mut().zip(x.excluded) {
                                *v += usize::from(b)
                            }
                        }
                    }
                    out.push(json!([name, run, n, copies, excluded, count]));
                }
            }
            out.push(json!([
                "match",
                "incompatible_inputs",
                "local_arm",
                "no_local_veto",
                "independent_rows_required",
                "necessary_only"
            ]));
            out.push(json!(["ns", "bytes", "match_and_1000x_not_excluded"]));
            out.push(json!([
                "work",
                ["replicate", "strata", "set", "run0", "id?"]
            ]));
            out.push(json!([
                "work",
                ["replicate", "strata", "filter", "run0", "field"]
            ]));
            return Some(out);
        }
        let [kind, r, tail @ ..] = args else {
            return None;
        };
        let run = side(r)?;
        let source = self.proof.get(3 + run)?;
        out.push(json!([
            "run0", run, source[0], source[1], "gate", source[2]
        ]));
        if kind == "filter" {
            let [field] = tail else { return None };
            let which = FILTER.iter().position(|x| *x == field)?;
            for (name, cards) in sets.into_iter().zip(&self.series) {
                for (id, c) in cards {
                    if c.local(run).is_some_and(|x| x.select(c, run)[which]) {
                        out.push(json!(["work", ["replicate", "strata", name, run, id]]));
                    }
                }
            }
            return Some(out);
        }
        let cards = &self.series[sets.iter().position(|s| *s == kind)?];
        out.push(json!([
            "id",
            ["spread", "regression", "gain_missing"],
            "excludes_1000x_ns_B",
            "arm",
            "identical_series",
            "match"
        ]));
        match tail {
            [] => out.extend(cards.iter().map(|(id, c)| c.line(id, run))),
            [key] => {
                let id = key.as_str()?;
                let c = cards.get(id)?;
                out.push(c.line(id, run));
                out.push(json!(["work", ["replicate", kind, id]]));
                if c.strata.is_empty() {
                    return Some(out);
                }
                out.push(json!([
                    "series",
                    "primary",
                    "gain_required",
                    "identical",
                    "flags",
                    "excludes_1000x_ns_B"
                ]));
                out.push(json!([
                    "column",
                    "min",
                    "pair0",
                    "max",
                    "pair0",
                    "spread_bp",
                    "pairs",
                    plan::MIN_PAIRS
                ]));
                for p in &c.strata {
                    let mut x = Local::default();
                    x.add(p, run);
                    out.push(json!([
                        p.part,
                        primary(p.part),
                        p.gain,
                        p.identical,
                        x.flags(),
                        primary(p.part).then_some(x.excluded)
                    ]));
                    p.data[run].emit(&mut out);
                }
            }
            _ => return None,
        }
        Some(out)
    }
}

#[cfg(test)]
mod tests;
