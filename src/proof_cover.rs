use crate::{R, Value, json};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, HashMap};

mod project;

const BYTES: usize = 1 << 18;
type Atom<'a> = (&'a str, Option<&'a str>);
type Slot = (u8, u8);

pub struct ReplayCover<'a> {
    binding: &'a Value,
    rows: &'a [Value],
    owners: Vec<usize>,
    slots: Vec<Vec<Slot>>,
    seal: String,
}

fn name(v: &Value) -> bool {
    v.as_str().is_some_and(|s| {
        !s.is_empty()
            && !s
                .chars()
                .any(|c| c.is_whitespace() || c.is_control() || matches!(c, '#' | '"'))
    })
}

fn valid(binding: &Value) -> bool {
    let Some([market, actor, deals, needs, session, engine]) =
        binding.as_array().map(Vec::as_slice)
    else {
        return false;
    };
    (actor.is_null() || name(actor))
        && [market, deals, needs, session, engine].iter().all(|h| {
            h.as_str().is_some_and(|s| {
                s.len() == 64
                    && s.bytes()
                        .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
            })
        })
}

fn atom(c: &Value) -> Option<Atom<'_>> {
    let fields = c.as_object()?;
    if !name(&c["name"])
        || !fields.iter().all(|(k, v)| match k.as_str() {
            "name" => true,
            "environment" => name(v),
            "policy" => matches!(v.as_str(), Some("proved" | "tested" | "assumed")),
            "check" | "input" => v.as_str().is_some_and(|s| !s.is_empty()),
            _ => false,
        })
    {
        return None;
    }
    Some((c["check"].as_str()?, c["input"].as_str()))
}

fn conditions<'a>(row: &'a Value, id: &Value) -> Option<&'a [Value]> {
    if row.as_object()?.len() != 2 || &row["id"] != id {
        return None;
    }
    let list = row["conditions"].as_array()?;
    (1..=64).contains(&list.len()).then_some(list.as_slice())
}

fn minimum(n: usize, masks: impl Iterator<Item = u16>) -> u16 {
    let mut required = 0;
    let mut alternatives = Vec::new();
    for mask in masks {
        if mask.is_power_of_two() {
            required |= mask
        } else {
            alternatives.push(mask)
        }
    }
    alternatives.retain(|m| m & required == 0);
    if alternatives.is_empty() {
        return required;
    }
    alternatives.sort_unstable();
    alternatives.dedup();
    let free = alternatives.iter().fold(0, |a, m| a | m);
    let mut best = free;
    let mut count = n as u32 + 1;
    let mut try_set = free;
    while try_set != 0 {
        let size = try_set.count_ones();
        if size <= count && alternatives.iter().all(|m| m & try_set != 0) {
            best = try_set;
            count = size;
        }
        try_set = (try_set - 1) & free;
    }
    required | best
}

impl<'a> ReplayCover<'a> {
    pub fn compile(binding: &'a Value, requests: &'a Value) -> R<Self> {
        if !valid(binding) {
            return Err((27, 1));
        }
        let rows = requests
            .as_array()
            .filter(|s| (1..=16).contains(&s.len()))
            .ok_or((4, 2))?;
        let body = serde_json::to_vec(&(77, binding, requests)).map_err(|_| (27, 2))?;
        if body.len() > BYTES {
            return Err((4, 2));
        }
        let id = &rows[0]["id"];
        if !name(id) {
            return Err((27, 2));
        }
        let mut masks = HashMap::<&Value, u16>::new();
        let mut first = BTreeMap::new();
        let mut pages = Vec::new();
        for (i, row) in rows.iter().enumerate() {
            let list = conditions(row, id).ok_or((27, i))?;
            let mut keys = BTreeMap::new();
            for (j, c) in list.iter().enumerate() {
                if keys.insert(atom(c).ok_or((27, i))?, j).is_some() {
                    return Err((27, i));
                }
                *masks.entry(c).or_default() |= 1 << i;
            }
            if i == 0 {
                first = keys
            } else if !first.keys().eq(keys.keys()) {
                return Err((27, i));
            }
            pages.push(list);
        }
        let chosen = minimum(rows.len(), masks.values().copied());
        let mut owners = Vec::new();
        let mut picks = HashMap::new();
        for (i, list) in pages.iter().enumerate() {
            if chosen & (1 << i) != 0 {
                for (j, c) in list.iter().enumerate() {
                    picks.entry(c).or_insert((owners.len() as u8, j as u8));
                }
                owners.push(i);
            }
        }
        let slots = pages
            .iter()
            .map(|list| {
                list.iter()
                    .map(|c| picks.get(c).copied().ok_or((27, 2)))
                    .collect::<R<Vec<_>>>()
            })
            .collect::<R<Vec<_>>>()?;
        let mut hash = Sha256::new();
        hash.update(b"zyme.replay.cover.1\0");
        hash.update(body);
        hash.update(serde_json::to_vec(&(&owners, &slots)).map_err(|_| (27, 2))?);
        let seal = hex::encode(hash.finalize());
        Ok(Self {
            binding,
            rows,
            owners,
            slots,
            seal,
        })
    }

    pub fn owners(&self, live: &Value) -> Option<&[usize]> {
        (self.binding == live).then_some(&self.owners)
    }

    pub fn seal(&self) -> &str {
        &self.seal
    }
}

pub(crate) fn request(args: &[Value]) -> R<Value> {
    let [binding, requests, limit] = args else {
        return Err((27, 0));
    };
    let cap = limit
        .as_u64()
        .filter(|v| *v <= BYTES as u64)
        .ok_or((27, 3))?;
    let plan = ReplayCover::compile(binding, requests)?;
    let size = serde_json::to_vec(&plan.slots).map_err(|_| (27, 2))?.len();
    Ok(json!([
        77,
        plan.seal,
        plan.owners,
        size,
        (size as u64 <= cap).then_some(plan.slots),
        false
    ]))
}

#[cfg(test)]
mod tests;
