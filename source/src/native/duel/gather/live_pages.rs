use super::super::Task;
use crate::Result;
use serde_json::{Value, json};
use std::{collections::BTreeMap, fmt::Write};

type Query = (u16, Option<u16>);

#[derive(Clone, Default)]
struct Head {
    seed: String,
    deposits: BTreeMap<u16, u64>,
    active: BTreeMap<String, (u16, u64)>,
}

impl Head {
    fn offer(&mut self, actor: u16, id: u16) -> Result<()> {
        let amount = 11 + u64::from(id) % 23;
        if self
            .active
            .insert(format!("c{id}"), (actor, amount))
            .is_some()
        {
            return Err("pages_duplicate".into());
        }
        writeln!(self.seed, "offer c{id} a{actor} {amount}")?;
        Ok(())
    }

    fn cancel(&mut self, id: u16) -> Result<()> {
        let (actor, _) = self
            .active
            .remove(&format!("c{id}"))
            .ok_or("pages_cancel")?;
        writeln!(self.seed, "cancel c{id} a{actor}")?;
        Ok(())
    }

    fn claims(&self, actor: u16) -> impl Iterator<Item = (&str, u64)> {
        self.active
            .iter()
            .filter_map(move |(id, &(owner, amount))| {
                (owner == actor).then_some((id.as_str(), amount))
            })
    }

    fn cursor(&self, actor: u16, offset: usize) -> Result<Query> {
        let (id, _) = self.claims(actor).nth(offset).ok_or("pages_offset")?;
        let n = id.strip_prefix('c').ok_or("pages_claim")?.parse()?;
        Ok((actor, Some(n)))
    }

    fn page(&self, (actor, from): Query) -> Result<Value> {
        let who = format!("a{actor}");
        let deposited = self.deposits.get(&actor).copied().unwrap_or(0);
        let reserved = self.claims(actor).map(|(_, n)| n).sum::<u64>();
        let has = deposited.checked_sub(reserved).ok_or("pages_balance")?;
        let lower = from.map(|id| format!("c{id}")).unwrap_or_default();
        let mut rest = self.claims(actor).filter(|(id, _)| *id >= lower.as_str());
        let mut held = Vec::with_capacity(51);
        for (claim, reward) in rest.by_ref().take(50) {
            held.push(json!({
                "amount":null,"bond":null,"by":"","claim":claim,"due_on_day":null,
                "payer":who,"phase":"offered","reward":reward,"stake":null
            }));
        }
        if let Some((next, _)) = rest.next() {
            held.push(json!({"more":format!("balance {who} {next}")}));
        }
        Ok(json!({"can_withdraw":null,"has":has,"held":held,"today":0,"who":who}))
    }
}

fn snapshots() -> Result<[Head; 2]> {
    let mut a = Head::default();
    for actor in [0, 64, 128, 65535] {
        let amount = 10000 + u64::from(actor);
        a.deposits.insert(actor, amount);
        writeln!(a.seed, "deposit a{actor} {amount}")?;
    }
    for id in 0..=104 {
        a.offer(0, id)?;
        if id < 52 {
            a.offer(64, 500 + id)?;
        }
    }
    for id in [1000, 10000, 65535] {
        a.offer(0, id)?;
    }
    for id in [120, 123, 1234, 6553] {
        a.offer(128, id)?;
    }
    for id in [650, 6500, 65000, 65534] {
        a.offer(65535, id)?;
    }
    for id in [3, 11, 66, 518] {
        a.cancel(id)?;
    }
    let mut b = a.clone();
    for id in [0, 10, 100, 500, 123] {
        b.cancel(id)?;
    }
    b.offer(0, 1010)?;
    b.offer(65535, 6552)?;
    Ok([a, b])
}

fn queries([a, b]: &[Head; 2]) -> Result<Vec<Query>> {
    Ok(vec![
        (0, None),
        (64, None),
        (0, Some(65535)),
        (128, Some(100)),
        (65535, None),
        (64, Some(518)),
        (0, Some(11)),
        (192, None),
        (0, Some(0)),
        (64, Some(0)),
        a.cursor(0, 50)?,
        (0, Some(1)),
        (65535, Some(65535)),
        (0, Some(10)),
        (128, Some(123)),
        b.cursor(0, 50)?,
        (0, Some(100)),
        a.cursor(64, 50)?,
        (0, Some(1000)),
        (63, Some(65535)),
        (0, Some(10000)),
        (0, Some(2)),
        (64, Some(500)),
        a.cursor(0, 100)?,
        (0, Some(65)),
        (128, None),
        (0, Some(65534)),
        (0, Some(9)),
        (64, None),
        b.cursor(0, 100)?,
        (0, None),
    ])
}

pub(super) fn make() -> Result<[Task; 2]> {
    let heads = snapshots()?;
    let queries = queries(&heads)?;
    let mut input = String::new();
    for &(actor, cursor) in &queries {
        write!(input, "balance a{actor}")?;
        if let Some(id) = cursor {
            write!(input, " c{id}")?;
        }
        input.push('\n');
    }
    let materialize = |head: &Head| -> Result<Task> {
        let mut expected = Vec::new();
        for &query in &queries {
            serde_json::to_writer(&mut expected, &head.page(query)?)?;
            expected.push(b'\n');
        }
        Ok(Task {
            batch: head.seed.as_bytes().to_vec(),
            reads: input.as_bytes().repeat(6),
            answers: expected.repeat(6),
            ack: Vec::new(),
        })
    };
    let [a, b] = [materialize(&heads[0])?, materialize(&heads[1])?];
    if a.answers == b.answers {
        return Err("pages_stale".into());
    }
    Ok([a, b])
}

#[test]
fn same_queries_cross_a_head_change() -> Result<()> {
    let [a, b] = make()?;
    assert_eq!(a.reads, b.reads);
    assert!(b.batch.starts_with(&a.batch));
    let field = |t: &Task| -> Result<Value> {
        Ok(serde_json::from_slice(
            t.answers.split(|&b| b == b'\n').nth(1).unwrap(),
        )?)
    };
    let before = field(&a)?;
    let after = field(&b)?;
    assert_eq!(before["has"], 8892);
    assert_ne!(before["has"], after["has"]);
    assert_eq!(before["held"][50]["more"], "balance a64 c551");
    Ok(())
}
