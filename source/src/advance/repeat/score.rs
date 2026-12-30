use super::{Graph, Result, Value, hash, json, require};
use crate::{native::duel, plan::MIN_PAIRS};
use duel::columns::samples::decision::ledger;

type Run = [[u64; 6]; MIN_PAIRS];
pub(super) type Pair = [Run; 2];

pub(super) fn samples(graphs: [&Graph; 2], table: &str, id: &str) -> Result<Pair> {
    graphs[0]
        .paired
        .replicate(&graphs[1].paired, table, id)
        .ok_or_else(|| format!("replica_samples/{table}/{id}").into())
}

pub(super) fn peer(g: [&Graph; 2], part: &str, requests: &Pair) -> Result<Pair> {
    let windows = samples(g, "event_windows", part)?;
    let arm = |i| ledger::contrast(&windows[i], &requests[i]).ok_or("replica_windows");
    Ok([arm(0)?, arm(1)?])
}

#[derive(Clone)]
pub(super) struct Bound {
    pub stats: [u64; 6],
    pub extremes: [[usize; 2]; 2],
}

pub(super) struct Cost {
    pub subject: String,
    pub ratio: [u64; 2],
    pub bounds: [Bound; 4],
    pub reason: Option<String>,
}

impl Cost {
    pub fn evaluate(pair: &Pair, subject: String, require_gain: bool) -> Result<Self> {
        let ident = pair[0] == pair[1];
        let report = if ident {
            duel::assess_single(&pair[0])
        } else {
            duel::repeated(&pair[0], &pair[1])
        }
        .ok_or("replica_cost")?;
        let mut bounds = Vec::with_capacity(4);
        for (i, k) in ["baseline", "candidate"].into_iter().enumerate() {
            for j in 0..2 {
                let stats: [u64; 6] = serde_json::from_value(report[k][j].clone())?;
                let col = 2 + i * 2 + j;
                let find = |n| {
                    pair.iter()
                        .enumerate()
                        .find_map(|(run, rows)| {
                            rows.iter().position(|r| r[col] == n).map(|p| [run, p])
                        })
                        .ok_or("replica_extreme")
                };
                bounds.push(Bound {
                    stats,
                    extremes: [find(stats[0])?, find(stats[4])?],
                });
            }
        }
        let reason = if ident {
            Some("identical_series".to_owned())
        } else {
            report["reasons"]
                .as_array()
                .ok_or("replica_reason")?
                .iter()
                .find(|x| require_gain || *x != "no_drop_gt_3pct")
                .and_then(Value::as_str)
                .map(str::to_owned)
        };
        Ok(Self {
            subject,
            ratio: serde_json::from_value(report["ratio_milli"].clone())?,
            bounds: bounds.try_into().map_err(|_| "replica_bounds")?,
            reason,
        })
    }
}

pub(super) fn row<'a>(g: &'a Graph, kind: &str, id: &str) -> Result<&'a Value> {
    let rows = g
        .ledger
        .as_ref()
        .and_then(Value::as_array)
        .ok_or("replica_rows")?;
    let mut it = rows.iter().filter(|r| r[0] == kind && r[1] == id);
    let first = it.next().ok_or("replica_row")?;
    require(it.next().is_none(), "replica_duplicate")?;
    Ok(first)
}

pub(super) fn identity(value: &Value) -> Result<String> {
    Ok(hash(&serde_json::to_vec(value)?))
}

pub(super) fn binding(g: &Graph, name: &str, i: usize, part: &str) -> Result<(String, bool)> {
    if name == "replay_cover" {
        let ledger = g
            .ledger
            .as_ref()
            .and_then(Value::as_array)
            .ok_or("replica_cover")?;
        let members: Vec<_> = ledger
            .iter()
            .filter(|r| r[0] == name && r[1] == part)
            .collect();
        require(
            members.len() == 5 && members[0][2] == "calls" && members[1][2] == "mcp_tx_rx_B",
            "replica_cover",
        )?;
        return Ok((
            identity(&json!([row(g, name, "scope")?, members[..2]]))?,
            members[4][3] == json!([]),
        ));
    }
    let (key, pass) = ledger::repetition(g, name, i).ok_or("replica_contract")?;
    Ok((key.to_owned(), pass))
}

pub(super) fn program(
    own: &Value,
    peer: &Value,
    spec: &Value,
    hold: Option<&str>,
) -> Result<Value> {
    for row in [own, peer] {
        let arm = row[3].as_u64().filter(|n| *n <= 1).ok_or("replica_arm")? as usize;
        require(
            row[0] == "optimize"
                && row[1] == spec[0]
                && row[2] == spec[1]
                && (if arm == 0 {
                    row[4].is_string()
                } else {
                    row[4].is_null()
                })
                && row[5][1] == spec[5]
                && row[6][1] == spec[3][arm]
                && row[6][2] == spec[3][2]
                && row[7][1] == spec[4][arm]
                && row[7][2] == spec[4][2],
            "replica_arm_scope",
        )?;
    }
    require(
        own[5] == peer[5]
            && own[6][0] == peer[6][0]
            && own[7][0] == peer[7][0]
            && own[8] == peer[8],
        "replica_source",
    )?;
    let arm = usize::from(hold.is_none());
    require(arm == 0 || (own[3] == 1 && peer[3] == 1), "replica_veto")?;
    let mut r = own.clone();
    r[3] = json!(arm);
    r[4] = json!(hold);
    r[6][1] = spec[3][arm].clone();
    r[7][1] = spec[4][arm].clone();
    Ok(r)
}
