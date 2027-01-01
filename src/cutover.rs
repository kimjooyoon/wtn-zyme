use crate::{R, Value, json, library::hash, tranche::Step};

pub(crate) const STEPS: &[Step] = &[Step {
    id: 2250,
    key: "checkpoint.cutover",
    name: "pq_cutover",
    fields: &["0 inventory | 1 anchor | 2 review | 3 action | pq-images.2 object"],
    tags: "pq_cutover wtn post quantum ml-dsa-87 ml-dsa-65 pq-anchor pq-cutover pq-action wallet validator treasury award recovery hold",
    out: "first filename, blocked_rows zero based in images, reported status only, no authority",
    after: None,
}];

const SOURCE: &str = "67f2e5bcf62565b2cf86b9fb2b436504c40f2235";
const ID: &str = "wtn.native.pq-images.2";
const ROLES: &str = "39c48b12e36e26d759b80463382e6225309030750daccc2015ad96ef654b3c21";

fn inventory(v: &Value) -> R<Value> {
    let bad = (27, 0);
    if v["id"] != ID
        || v["basis"] != "operator_files_only"
        || !["ready", "sign", "activation", "retry"]
            .iter()
            .all(|s| v[*s] == false)
        || !["runtime", "legacy_disabled", "issuer_authorized", "current"]
            .iter()
            .all(|s| v.get(*s).is_some_and(Value::is_null))
        || !v["authority"].as_array().is_some_and(Vec::is_empty)
    {
        return Err(bad);
    }
    let rows = v["images"].as_array().filter(|a| a.len() == 9).ok_or(bad)?;
    let mut names = [[""; 2]; 9];
    let mut blocked = serde_json::Map::new();
    let mut first = None;
    for (i, row) in rows.iter().enumerate() {
        let err = (27, i);
        let [role, name, status, n, digest] = row.as_array().ok_or(err)?.as_slice() else {
            return Err(err);
        };
        names[i] = [
            role.as_str().filter(|s| s.len() <= 32).ok_or(err)?,
            name.as_str().filter(|s| s.len() <= 32).ok_or(err)?,
        ];
        match status.as_str() {
            Some("observed")
                if n.as_u64().is_some_and(|n| (1..=256 << 20).contains(&n))
                    && digest.as_str().is_some_and(|s| {
                        s.len() == 64
                            && s.bytes()
                                .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
                    }) => {}
            Some(reason @ ("absent" | "changed" | "refused" | "unknown"))
                if n.is_null() && digest.is_null() =>
            {
                first.get_or_insert(name);
                blocked
                    .entry(reason)
                    .or_insert_with(|| json!([]))
                    .as_array_mut()
                    .ok_or(err)?
                    .push(json!(i));
            }
            _ => return Err(err),
        }
    }
    let next = if blocked.is_empty() {
        "independent_image_review"
    } else {
        "incomplete_image_set"
    };
    if v["complete"] != blocked.is_empty() || v["next"] != next || hash(&json!(names)) != ROLES {
        return Err(bad);
    }
    Ok(json!({"first":first,"blocked_rows":blocked,"next":next,"verified":false}))
}

pub(crate) fn run(op: &str, args: &[&Value]) -> R<Value> {
    let ("pq_cutover", [arg]) = (op, args) else {
        return Err((27, 0));
    };
    let mut out = match arg.as_u64() {
        Some(0) => {
            json!({"wtn":SOURCE,"argv":["wtn-asset","pq-cutover","BIN_DIR"],"hold_exit":2,"input":ID})
        }
        Some(1) => {
            json!({"argv":["wtn-asset","pq-anchor"],"stdin":["policy.json","1.ml65"],"encoding":"concatenated_bytes","height":1})
        }
        Some(2) => {
            json!({"argv":["wtn-asset","pq"],"pointer":"/transition/floor/observe/cutover","v":2,
                "from":"wtn.native.ml-dsa-65.1","to":"wtn.native.ml-dsa-87.1","cutover_hold":2})
        }
        Some(3) => {
            json!({"argv":["wtn-asset","pq"],"id":"wtn.native.pq-action.1",
                "pointer":"/transition/floor/observe/cutover/finality/action","cutover_hold":2})
        }
        None if arg.is_object() => inventory(arg)?,
        _ => return Err((27, 0)),
    };
    out["authority"] = json!([]);
    out["ready"] = json!(false);
    out["current"] = Value::Null;
    out["sign"] = json!(false);
    out["retry"] = json!(false);
    Ok(out)
}
