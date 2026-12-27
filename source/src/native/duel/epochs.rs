use super::{Path, Result, Row, SCOPE, Value, check, hash, json, launch, review::paired};
use std::{process::Command, sync::OnceLock};
use wtn_zyme::{Agent, Epochs, book::post::input::decode};

mod fixture;
mod image;
#[cfg(test)]
mod tests;

pub(in super::super) fn probe(args: &[String]) -> Result<Value> {
    let filter = match args {
        [] => None,
        [k] => Some(k.parse::<u16>()?),
        _ => return Err("epoch_args".into()),
    };
    check(
        filter.is_none_or(|code| Epochs::steps().any(|(op, _)| op == code)),
        "epoch_id",
    )?;
    let wt = super::path("WTN")?;
    let zy = super::path("ZYME_BRIDGE")?;
    let meter = super::path("ZYME_METER")?;
    let bins = [wt.as_path(), zy.as_path()];
    let barrier = publication(Some(bins))?;
    let mut observed = Vec::new();
    let image = image::after();
    for ((op, _), id) in Epochs::steps()
        .zip(ids())
        .filter(|((op, _), _)| filter.is_none_or(|k| k == *op))
    {
        let case = fixture::Case::make(op, id)?;
        for arm in 0..2 {
            paired::sample(&meter, bins, &image, &case.input, arm, |v, a, c| {
                case.verify(v, a, c)
            })
            .map_err(|e| format!("epoch/{op}/{arm}/{e}"))?;
        }
        let s = case.spec;
        observed.push(json!([op, id, s[5], s[6], s[4]]));
    }
    Ok(
        json!({"workers":barrier[7],"steps":observed,"pairs":1,"promote":false,"dispatch":false,"authority":[]}),
    )
}

pub(crate) const FILE: &str = "wtn-zyme/source/src/native/duel/epochs.rs";
pub(crate) const PROOF: (&str, &[u8]) = (
    "proof/ledger/epochs.smt2",
    include_bytes!("../../../../proof/ledger/epochs.smt2"),
);

pub(crate) fn ids() -> impl ExactSizeIterator<Item = &'static str> {
    static NAMES: OnceLock<Vec<String>> = OnceLock::new();
    NAMES
        .get_or_init(|| {
            Epochs::steps()
                .map(|(_, key)| format!("wtn-zyme#{key}"))
                .collect()
        })
        .iter()
        .map(String::as_str)
}

fn publication(bins: Option<[&Path; 2]>) -> Result<Value> {
    let before = image::base();
    let after = image::after();
    let pin = hash(&before);
    let asks = image::asks();
    let old = fixture::answers(66);
    let new = fixture::answers(72);
    let writes = std::str::from_utf8(image::ADVANCE)?
        .lines()
        .map(decode)
        .collect::<Option<Vec<_>>>()
        .ok_or("epoch_write")?;
    let reads = (0..=image::LAST).map(|id| [id]).collect::<Vec<_>>();
    let q = json!([64, 104, pin, writes, reads, 8192]);
    let product = Agent::open(None)
        .and_then(|mut a| a.request(&q))
        .map_err(|_| "epoch_compile")?;
    let wire = hex::decode(product[3].as_str().ok_or("epoch_wire")?)?;
    let tag = product[1][3].as_str().ok_or("epoch_tag")?;
    let ack = b"{\"added\":6}\n";
    let held = image::root(&old, 66)?;
    let active = image::root(&new, 72)?;
    let cohort = (1..=256).map(|i| [1, i, i, 1]).collect::<Vec<_>>();
    let pinned = Epochs::open(&json!([held])).map_err(|_| "epoch_pinned")?;
    let handles = pinned
        .run(&json!([[960, 66, cohort]]), &json!(65536))
        .map_err(|_| "epoch_workers")?;
    if let Some([wt, zy]) = bins {
        let dir = launch::fresh(&before)?;
        let read = |expected: &[u8]| -> Result<()> {
            let out = launch::run(wt, 1, &dir.0, &asks, expected.len())?;
            check(
                out.status.success() && out.stderr.is_empty() && out.stdout == expected,
                "epoch_read",
            )
        };
        read(&old)?;
        launch::image(&dir.0, &before)?;
        let out = launch::run(wt, 0, &dir.0, image::ADVANCE, ack.len())?;
        check(
            out.status.success() && out.stderr.is_empty() && out.stdout == ack,
            "epoch_add",
        )?;
        read(&new)?;
        launch::image(&dir.0, &after)?;
        let dir = launch::fresh(&before)?;
        let mut cmd = Command::new(zy);
        cmd.arg("104")
            .arg(&dir.0)
            .arg(&pin)
            .arg(tag)
            .args(SCOPE.map(|v| v.to_string()));
        let out = launch::capture(cmd, &dir.0, &wire, ack.len() + new.len())?;
        check(
            out.status.success()
                && out.stderr.is_empty()
                && out.stdout.strip_prefix(ack) == Some(new.as_slice()),
            "epoch_commit",
        )?;
        launch::image(&dir.0, &after)?;
    }
    let queries = cohort
        .iter()
        .enumerate()
        .map(|(i, owner)| json!([961, 66, owner, handles[2][0][1][i], [2, 3, 2]]))
        .collect::<Vec<_>>();
    let prior = pinned
        .run(&json!(queries), &json!(65536))
        .map_err(|_| "epoch_retained")?;
    let expected = json!([66, [[2, 2, 2, 102], [3, 3, 3, 103], [2, 2, 2, 102]], []]);
    let workers = prior[2]
        .as_array()
        .ok_or("epoch_fanout")?
        .iter()
        .filter(|&v| *v == expected)
        .count();
    check(workers == 256 && held[2] != active[2], "epoch_torn")?;
    Ok(json!([
        pin,
        hash(&after),
        hash(&asks),
        hash(&old),
        hash(&new),
        hash(ack),
        tag,
        workers,
        hash(&serde_json::to_vec(&prior)?)
    ]))
}

pub(super) fn collect(meter: &Path, bins: [&Path; 2]) -> Result<Value> {
    let barrier = publication(Some(bins))?;
    let image = image::after();
    let mut trials = Vec::new();
    for ((op, _), id) in Epochs::steps().zip(ids()) {
        let case = fixture::Case::make(op, id)?;
        let costs = paired::compare(meter, bins, &image, &case.input, |v, arm, sample| {
            case.verify(v, arm, sample)
        })?;
        trials.push((case.spec, costs));
    }
    Ok(json!([hash(PROOF.1), barrier, trials]))
}

fn expected() -> Result<&'static Value> {
    static CACHE: OnceLock<Value> = OnceLock::new();
    if let Some(c) = CACHE.get() {
        return Ok(c);
    }
    let cases = Epochs::steps()
        .zip(ids())
        .map(|((op, _), id)| fixture::Case::make(op, id).map(|v| v.spec))
        .collect::<Result<Vec<_>>>()?;
    check(cases.len() == 10, "epoch_ids")?;
    Ok(CACHE.get_or_init(move || json!(cases)))
}

pub(super) fn verify(raw: &Value) -> Result<Vec<Vec<Row>>> {
    let [proof, barrier, trials] = raw.as_array().ok_or("epoch_shape")?.as_slice() else {
        return Err("epoch_shape".into());
    };
    check(
        *proof == hash(PROOF.1) && *barrier == publication(None)?,
        "epoch_proof",
    )?;
    let checks = expected()?;
    trials
        .as_array()
        .filter(|v| v.len() == ids().len())
        .ok_or("epoch_count")?
        .iter()
        .enumerate()
        .map(|(i, trace)| {
            let [spec, rows] = trace.as_array().ok_or("epoch_trace")?.as_slice() else {
                return Err("epoch_trace".into());
            };
            check(*spec == checks[i], "epoch_subject")?;
            paired::reduce(rows)
        })
        .collect()
}
