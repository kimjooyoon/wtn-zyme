use super::{Index, Value, json};
#[cfg(test)]
mod tests;
use crate::native::duel::{CLOSE_IDS, FLIGHT_IDS, REVIEW_ID};

const ROLES: [&str; 7] = [
    "host", "recipe", "meter", "wtn", "bridge", "heap", "session",
];
const PATHS: [&str; 5] = [
    "/meter/1",
    "/bins/0",
    "/bins/1",
    "/columns/5/0",
    "/phase/3/12/1",
];
pub(super) type Pack = [[u8; 32]; ROLES.len()];

pub(super) fn capture(raw: &Value) -> Option<Box<Pack>> {
    let original = raw["scale"][0].as_array()?.last()?;
    let scope = &original[1][0];
    if original[0] != "original" || raw["columns"][5][0] != raw["phase"][3][11][1] {
        return None;
    }
    let mut out = Box::new(Pack::default());
    for (i, target) in out.iter_mut().enumerate() {
        let value = if i < 2 {
            &scope[i + 2]
        } else {
            raw.pointer(PATHS[i - 2])?
        };
        if !crate::record::digest(value) {
            return None;
        }
        hex::decode_to_slice(value.as_str()?, target).ok()?;
    }
    Some(out)
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct Scope(u8);

impl Scope {
    pub(crate) fn names(self) -> impl DoubleEndedIterator<Item = &'static str> {
        ROLES
            .into_iter()
            .enumerate()
            .filter_map(move |(i, name)| (self.0 & (1 << i) != 0).then_some(name))
    }
    pub(crate) fn entry(self) -> Value {
        json!(self.names().collect::<Vec<_>>())
    }
}

const METER: Scope = Scope(0b111);
const WTN: Scope = Scope(0b1111);
const BRIDGE: Scope = Scope(0b11111);
const STAGE: Scope = Scope(0b111111);
const SESSION: Scope = Scope(0b1111111);

impl Index {
    pub(crate) fn inputs(&self, table: &str, id: &str) -> Option<Scope> {
        Some(match table {
            "resident" => METER,
            "trial" if self.get("columns", id).is_some() => METER,
            "trial" if id == REVIEW_ID || FLIGHT_IDS.contains(&id) || CLOSE_IDS.contains(&id) => {
                WTN
            }
            "trial" => BRIDGE,
            "ledger" => match id {
                "replay_cover" => WTN,
                "event_session" => SESSION,
                "event_stage" => STAGE,
                id if crate::advance::repeat::read::known(id) => BRIDGE,
                id if crate::advance::repeat::batch::known(id) => BRIDGE,
                id if wtn_zyme::book::decision::TABLES.iter().any(|s| s.0 == id) => BRIDGE,
                _ => return None,
            },
            _ => return None,
        })
    }
}

#[cfg_attr(test, derive(Default))]
pub(crate) struct Compared {
    packs: [Pack; 2],
    drift: Scope,
}

impl Compared {
    pub(crate) fn between(a: &Index, b: &Index) -> Option<Self> {
        let packs = [**a.3.as_ref()?, **b.3.as_ref()?];
        let mut drift = Scope::default();
        for (i, (x, y)) in packs[0].iter().zip(&packs[1]).enumerate() {
            if x != y {
                drift.0 |= 1 << i;
            }
        }
        Some(Self { packs, drift })
    }
    pub(crate) fn veto(&self, required: Scope) -> Option<String> {
        let bad = Scope(self.drift.0 & required.0);
        bad.names().next_back().map(|name| match name {
            "host" | "recipe" => format!("{name}_mismatch"),
            _ => format!("{name}_binary_mismatch"),
        })
    }
    pub(crate) fn rows(&self) -> Vec<Value> {
        let mut out = vec![json!(["mismatch", self.drift.entry(), "dispatch", false])];
        for (i, name) in ROLES.into_iter().enumerate() {
            if i < 2 {
                out.push(json!([
                    name,
                    "/ledger/raw/scale/0",
                    "last",
                    "original",
                    1,
                    0,
                    i + 2
                ]));
            } else {
                out.push(json!([name, format!("/ledger/raw{}", PATHS[i - 2])]));
            }
            let same = self.packs[0][i] == self.packs[1][i];
            if same {
                out.push(json!([name, "both", hex::encode(self.packs[0][i])]));
            } else {
                for j in 0..2 {
                    out.push(json!([name, j, hex::encode(self.packs[j][i])]));
                }
            }
        }
        out
    }
}
