use crate::{R, library::array};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::collections::BTreeSet;

mod layout;
mod store;
pub use store::run;
const MAX: usize = 1 << 20;
const BASE: &str = "82fb78f501007281dc0d701a235c29f91cdee978";

fn pin(bytes: &[u8]) -> String {
    hex::encode(Sha256::digest(bytes))
}

fn walk(a: &Value, b: &Value, path: &mut Vec<Value>, rows: &mut Vec<Value>) -> R<()> {
    if path.len() > 96 || rows.len() >= 4096 {
        return Err((4, path.len()));
    }
    if a == b {
        return Ok(());
    }
    match (a, b) {
        (Value::Object(x), Value::Object(y)) => {
            for key in x.keys().chain(y.keys()).collect::<BTreeSet<_>>() {
                path.push(json!(key));
                match (x.get(key), y.get(key)) {
                    (Some(m), Some(n)) => walk(m, n, path, rows)?,
                    (_, Some(n)) => rows.push(json!(["set", path, n])),
                    _ => rows.push(json!(["del", path])),
                }
                path.pop();
                if rows.len() > 4096 {
                    return Err((4, rows.len()));
                }
            }
        }
        (Value::Array(x), Value::Array(y)) if x.len() == y.len() => {
            for (i, (m, n)) in x.iter().zip(y).enumerate() {
                if m != n {
                    path.push(json!(i));
                    walk(m, n, path, rows)?;
                    path.pop();
                }
            }
        }
        (Value::Array(x), Value::Array(y)) => {
            let start = x.iter().zip(y).take_while(|(m, n)| m == n).count();
            let end = x[start..]
                .iter()
                .rev()
                .zip(y[start..].iter().rev())
                .take_while(|(m, n)| m == n)
                .count();
            rows.push(json!([
                "splice",
                path,
                start,
                x.len() - start - end,
                y[start..y.len() - end]
            ]));
        }
        _ => rows.push(json!(["set", path, b])),
    }
    Ok(())
}

pub fn diff(a: &Value, b: &Value) -> R<Vec<Value>> {
    let mut rows = vec![];
    walk(a, b, &mut vec![], &mut rows)?;
    Ok(rows)
}

fn delta(a: Option<&Value>, b: Option<&Value>) -> R<Vec<Value>> {
    match (a, b) {
        (Some(a), Some(b)) => diff(a, b),
        (None, Some(v)) => Ok(vec![json!(["set", [], v])]),
        (Some(_), None) => Ok(vec![json!(["del", []])]),
        (None, None) => Ok(vec![]),
    }
}

fn index(k: &Value) -> R<usize> {
    k.as_u64()
        .and_then(|n| usize::try_from(n).ok())
        .ok_or((27, 0))
}

fn at<'a>(mut v: &'a mut Value, path: &[Value]) -> R<&'a mut Value> {
    for key in path {
        v = if let Some(key) = key.as_str() {
            v.get_mut(key)
        } else {
            v.get_mut(index(key)?)
        }
        .ok_or((25, 0))?;
    }
    Ok(v)
}

fn edit(target: &mut Option<Value>, row: &Value) -> R<()> {
    let [op, path, rest @ ..] = array(row, 0)? else {
        return Err((27, 0));
    };
    let path = array(path, 1)?;
    if path.len() > 96 {
        return Err((4, 0));
    }
    match (op.as_str(), rest) {
        (Some("set"), [next]) if path.is_empty() => *target = Some(next.clone()),
        (Some("del"), []) if path.is_empty() => *target = None,
        (Some("splice"), [start, count, values]) => {
            let dest = at(target.as_mut().ok_or((25, 0))?, path)?
                .as_array_mut()
                .ok_or((25, 0))?;
            let from = index(start)?;
            let to = from
                .checked_add(index(count)?)
                .filter(|v| *v <= dest.len())
                .ok_or((25, 0))?;
            dest.splice(from..to, array(values, 0)?.iter().cloned());
        }
        _ => {
            let (key, fields) = path.split_last().ok_or((27, 0))?;
            let parent = at(target.as_mut().ok_or((25, 0))?, fields)?;
            match (op.as_str(), rest, parent, key.as_str()) {
                (Some("set"), [v], Value::Object(m), Some(k)) => {
                    m.insert(k.to_owned(), v.clone());
                }
                (Some("del"), [], Value::Object(m), Some(k)) => {
                    m.remove(k).ok_or((25, 0))?;
                }
                (Some("set"), [v], Value::Array(a), None) => {
                    let i = index(key)?;
                    if i == a.len() {
                        a.push(v.clone())
                    } else {
                        *a.get_mut(i).ok_or((25, i))? = v.clone()
                    }
                }
                (Some("del"), [], Value::Array(a), None) if index(key)? < a.len() => {
                    a.remove(index(key)?);
                }
                _ => return Err((27, 0)),
            }
        }
    }
    Ok(())
}

fn reads(name: &str, base: Option<&[u8]>) -> Value {
    json!([[BASE, name, base.map(pin)]])
}
type Order = Option<Vec<Vec<String>>>;
type Program = (u8, String, Value, Order, Vec<Value>, Option<String>);
type Bytes = Option<Vec<u8>>;
fn encode(program: &Program) -> R<Vec<u8>> {
    let bytes = rmp_serde::to_vec(program).map_err(|_| (13, 0))?;
    if bytes.len() > MAX * 2 {
        return Err((4, 0));
    }
    Ok(bytes)
}
fn compile(
    name: &str,
    base: Option<&[u8]>,
    next: Option<&Value>,
    order: Order,
) -> R<(Vec<u8>, Bytes)> {
    let doc = base.map(layout::parse).transpose()?;
    let rows = delta(doc.as_ref().map(|t| &t.data), next)?;
    let out = next.map(|v| layout::render(v, &order)).transpose()?;
    let program = (
        1,
        name.to_owned(),
        reads(name, base),
        order,
        rows,
        out.as_deref().map(pin),
    );
    Ok((encode(&program)?, out))
}
fn replay(name: &str, base: Option<&[u8]>, bytes: &[u8]) -> R<(Bytes, Value)> {
    if bytes.len() > 2 * MAX {
        return Err((4, 0));
    }
    let program: Program = rmp_serde::from_slice(bytes).map_err(|_| (13, 0))?;
    let (version, path, deps, order, steps, expect) = &program;
    if *version != 1
        || path != name
        || deps != &reads(name, base)
        || steps.len() > 4096
        || encode(&program)? != bytes
    {
        return Err((36, 0));
    }
    let before = base.map(layout::parse).transpose()?.map(|t| t.data);
    let mut next = before.clone();
    for (i, step) in steps.iter().enumerate() {
        edit(&mut next, step).map_err(|(e, _)| (e, i))?;
    }
    if delta(before.as_ref(), next.as_ref())? != *steps || (next.is_none() && order.is_some()) {
        return Err((36, 1));
    }
    let out = next
        .as_ref()
        .map(|v| layout::render(v, order))
        .transpose()?;
    if out.as_deref().map(pin) != *expect || out.as_deref() == base {
        return Err((31, 0));
    }
    Ok((out, json!([name, pin(bytes), deps, steps.len(), expect])))
}

pub fn render(doc: &Value) -> R<Vec<u8>> {
    layout::render(doc, &None)
}
pub fn schema() -> Value {
    json!({"argv":[20],"base":BASE,"scope":["git_root","*.json"],"source":"ci/inputs/<path>.z",
        "read":["need","check","diff","steps","audit","scan","view"],"view":[20,"view","path","/pointer?"],"inputs":[20,"audit"],"bind":[20,"bind","audit.digest"],"write":["set","del","emit","rows","format","restore"],
        "set":[20,"set","path","/pointer","str|u64|i64|bool|null|array|object","value?"],
        "pipe":["emit","rows","render"],"rows":"ordered_fields","scan":"tracked","fault":["missing","stale","read","replay","bytes"],
        "actions":["sh","ci/actions.sh","check|emit"],"inputs_source":"ci/reads.json",
        "isolated":[20,"audit","trial|bundle"],
        "edges":["path","program_sha256","reads","steps","output_sha256"],"graph":[63,["needs","diff"]]})
}
