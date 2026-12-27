use super::{Path, Result, Value, exchange, hash, json, market, peak};
use std::process::Command;
use wtn_zyme::{Epochs, book::scatter};
#[path = "image.rs"]
mod image;

fn expand(roots: &Value, call: &Value) -> Result<Value> {
    let (op, arguments) = call
        .as_array()
        .and_then(|v| v.split_first())
        .ok_or("epoch_call")?;
    let op = u16::try_from(op.as_u64().ok_or("epoch_op")?)?;
    let root = |rev: &Value| {
        roots
            .as_array()
            .ok_or("epoch_roots")?
            .iter()
            .find(|v| v[1] == *rev)
            .ok_or("epoch_unknown")
    };
    let select = |ids: &Value| -> Result<Value> {
        Ok(Value::Array(
            ids.as_array()
                .ok_or("epoch_visible")?
                .iter()
                .map(|id| root(id).cloned())
                .collect::<std::result::Result<_, _>>()?,
        ))
    };
    let mut args: Vec<_> = arguments.iter().collect();
    let (subset, old, new);
    match (op, arguments) {
        (965, [_, _, ids]) => {
            subset = select(ids)?;
            args[2] = &subset;
        }
        (969, [ids, _, _]) => {
            subset = select(ids)?;
            args[0] = &subset;
        }
        (966, [_, a, b, _]) => {
            old = json!([root(&a[0])?, a[1]]);
            new = json!([root(&b[0])?, b[1]]);
            args[1] = &old;
            args[2] = &new;
        }
        (960..=964 | 967 | 968, [rev, ..]) => args[0] = root(rev)?,
        _ => return Err("epoch_args".into()),
    }
    Epochs::single(op, &args).map_err(|_| "epoch_scalar".into())
}

pub(super) fn run(bin: &Path, candidate: bool, v: &Value) -> Result<()> {
    let [_, old, calls] = v.as_array().ok_or("epoch_input")?.as_slice() else {
        return Err("epoch_shape".into());
    };
    let steps = calls
        .as_array()
        .filter(|s| (1..=256).contains(&s.len()))
        .ok_or("epoch_limit")?;
    let dir = std::env::current_dir()?;
    let ledger = image::after();
    let _doc = market::pinned(&dir.join("market.deals"), &ledger)?;
    let _needs = market::pinned(&dir.join("market.needs"), b"")?;
    let mut cmd = Command::new(bin);
    let input = if candidate {
        let rev = hex::decode(hash(&ledger))?
            .try_into()
            .map_err(|_| "epoch_pin")?;
        let bytes = scatter::encode(&rev, (0..=image::LAST).map(|k| Ok((k, None))))
            .map_err(|_| "epoch_frame")?;
        cmd.arg("103")
            .arg(&dir)
            .arg(hex::encode(scatter::seal(&bytes)));
        bytes
    } else {
        cmd.arg(&dir).args(["snapshot", "-"]);
        image::asks()
    };
    let observed = exchange(cmd, &input)?;
    let rss = peak()?;
    let images = json!([old, image::root(&observed, 72)?]);
    let (count, output) = if candidate {
        let out = Epochs::open(&images)
            .and_then(|bank| bank.run(calls, &json!(65536)))
            .map_err(|_| "epoch_batch")?;
        (1, out)
    } else {
        let outputs = steps
            .iter()
            .map(|call| expand(&images, call))
            .collect::<Result<Vec<_>>>()?;
        (steps.len(), json!([64, 105, outputs, false]))
    };
    let bytes = serde_json::to_vec(&output)?;
    if bytes.len() > 65536 {
        return Err("epoch_size".into());
    }
    println!(
        "{}",
        json!([count + 1, hash(&bytes), bytes.len(), hash(&observed), rss])
    );
    Ok(())
}
