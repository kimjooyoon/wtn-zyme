use super::{
    R, Value, list,
    quotes::{artifact, paired},
};
use crate::book::post;

pub(crate) fn route(scope: &Value, rows: &Value) -> R<Value> {
    let [request, grant, tag, exe, initial, results] = list(scope)? else {
        return Err((27, 0));
    };
    let [op, mode, rev, writes, reads] = list(request)? else {
        return Err((27, 1));
    };
    if *op != 64 || *mode != 80 || &initial[1] != rev {
        return Err((31, 1));
    }
    let size = artifact(initial)?;
    let compiled = post::preview(&Value::from(81), rev, writes, reads, grant)?;
    if compiled[4] != 0 || &compiled[1][3] != tag {
        return Err((31, 2));
    }
    let [left, right] = list(results)? else {
        return Err((27, 3));
    };
    let [ledger, output] = list(left)? else {
        return Err((27, 3));
    };
    if left != right
        || &ledger[1] == rev
        || size.checked_add(super::n(&compiled[2][3])?) != Some(artifact(ledger)?)
        || artifact(output)? <= super::n(&compiled[2][2])?
    {
        return Err((31, 3));
    }
    paired(4, scope, rows, exe)
}
