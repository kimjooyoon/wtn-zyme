use crate::{Result, Value, json};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

fn array(value: &Value) -> Result<&[Value]> {
    value
        .as_array()
        .map(Vec::as_slice)
        .ok_or_else(|| "manifest_array".into())
}

fn text(value: &Value) -> Result<&str> {
    value.as_str().ok_or_else(|| "manifest_text".into())
}

#[derive(Default)]
struct Links<'a> {
    current: bool,
    after: Option<&'a Value>,
    name: Option<&'a str>,
    tests: Vec<&'a str>,
    requires: BTreeSet<&'a str>,
    excludes_write: bool,
}

struct Task<'a> {
    id: &'a str,
    name: &'a str,
    tests: Vec<&'a str>,
}

fn mapping<'a>(
    graph: &'a Value,
    plan: &'a Value,
    gate: &Value,
    ids: &'a [String],
) -> Result<Vec<Task<'a>>> {
    if gate["qualified"] != true
        || !gate["batch"].is_object()
        || !gate["graph"].is_string()
        || gate["graph"] != plan["graph"]
        || ids.len() > 2047
    {
        return Err("manifest_gate".into());
    }
    if ids.is_empty() {
        return Ok(Vec::new());
    }
    let mut by_id = BTreeMap::new();
    for id in ids {
        if !id.starts_with("wtn-zyme#")
            || id.len() > 192
            || by_id.insert(id.as_str(), Links::default()).is_some()
        {
            return Err("manifest_id".into());
        }
    }
    for id in array(&plan["current"])? {
        if let Some(node) = by_id.get_mut(text(id)?) {
            node.current = true;
        }
    }
    for item in array(&plan["backlog"])? {
        if let Some(node) = by_id.get_mut(text(&item["id"])?)
            && node.after.replace(&item["after"]).is_some()
        {
            return Err("manifest_ambiguous_after".into());
        }
    }
    let files = graph["files"].as_object().ok_or("manifest_files")?;
    for edge in array(&graph["edges"])? {
        let [id, relation, to] = array(edge)? else {
            return Err("manifest_edge".into());
        };
        let rel = text(relation)?;
        if !matches!(rel, "task_name" | "checked_by" | "requires" | "excludes") {
            continue;
        }
        let Some(node) = by_id.get_mut(text(id)?) else {
            continue;
        };
        let target = text(to)?;
        match rel {
            "task_name" => {
                let name = target.strip_prefix("task/").ok_or("manifest_task_name")?;
                if name.is_empty()
                    || name.len() > 96
                    || !name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
                    || node.name.replace(name).is_some()
                {
                    return Err("manifest_mapping".into());
                }
            }
            "checked_by"
                if target.starts_with("wtn-zyme/tests/")
                    && files.get(target).is_some_and(|v| !v.is_null()) =>
            {
                if target.split('/').any(|s| matches!(s, "" | "." | "..")) {
                    return Err("manifest_test_path".into());
                }
                node.tests.push(target);
            }
            "requires" => {
                node.requires.insert(target);
            }
            "excludes" if target == "wtn-zyme#implicit_write" => node.excludes_write = true,
            _ => {}
        }
    }
    let mut names = BTreeSet::new();
    let mut tasks = Vec::with_capacity(ids.len());
    for id in ids {
        let node = by_id.remove(id.as_str()).ok_or("manifest_id")?;
        let after = node.after.ok_or("manifest_backlog")?;
        let name = node.name.ok_or("manifest_missing_name")?;
        if !node.current
            || node.tests.is_empty()
            || !node.excludes_write
            || !node.requires.contains("wtn-zyme#host_authority")
            || (!after.is_null() && !node.requires.contains(text(after)?))
            || !names.insert(name)
        {
            return Err(format!("manifest_binding/{id}").into());
        }
        tasks.push(Task {
            id,
            name,
            tests: node.tests,
        });
    }
    Ok(tasks)
}

fn requests(tasks: &[Task<'_>]) -> Result<Vec<u8>> {
    let mut bytes = Vec::new();
    for task in tasks {
        for (call, op, key) in [("find", "show", task.id), ("task", "needs", task.name)] {
            let frame = json!([52,{"call":call,"args":[op,key],"remaining":1024,"tokens":768}]);
            serde_json::to_writer(&mut bytes, &frame)?;
            bytes.push(b'\n');
        }
    }
    Ok(bytes)
}

fn data(row: &Value) -> Result<&[Value]> {
    let [op, page] = array(row)? else {
        return Err("manifest_reply".into());
    };
    let data = array(&page["data"])?;
    if op != 52
        || data.is_empty()
        || page["n"] != data.len()
        || !page["next"].is_null()
        || !page["fault"].is_null()
    {
        return Err("manifest_page".into());
    }
    Ok(data)
}

fn key<'a>(task: &Task<'_>, pair: &'a [Value]) -> Result<&'a str> {
    let [node, spec, ..] = data(&pair[0])? else {
        return Err("manifest_find".into());
    };
    let [run, name, fields] = array(&spec["args"])? else {
        return Err("manifest_args".into());
    };
    if task.id.strip_prefix("wtn-zyme#") != node[1].as_str()
        || spec["authority"] != "none"
        || spec["dispatch"] != false
        || spec["retry"] != false
        || spec["call"] != "task"
        || run != "run"
        || name != task.name
    {
        return Err("manifest_scope".into());
    }
    let fields = array(fields)?;
    let [header, slots @ ..] = data(&pair[1])? else {
        return Err("manifest_needs".into());
    };
    let digest = text(&header[1])?;
    if header[0] != "plan"
        || header[2] != fields.len()
        || header[3] != "pure"
        || digest.len() != 64
        || !digest
            .bytes()
            .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
        || fields.len() != slots.len()
        || slots.iter().enumerate().any(|(i, row)| {
            row[0] != "require" || row[1] != i || !fields[i].is_string() || row[2] != fields[i]
        })
    {
        return Err("manifest_signature".into());
    }
    Ok(digest)
}

fn assemble(
    tasks: &[Task<'_>],
    rows: &[Value],
    gate: &Value,
    restart: &Value,
    models: &Value,
) -> Result<Value> {
    if rows.len() != 2 * tasks.len() {
        return Err("manifest_count".into());
    }
    let mut checks = BTreeSet::new();
    let mut bound = Vec::with_capacity(tasks.len());
    for (task, pair) in tasks.iter().zip(rows.as_chunks::<2>().0) {
        let digest = key(task, pair)?;
        checks.extend(task.tests.iter().copied());
        bound.push(json!([task.id, task.name, digest, task.tests]));
    }
    Ok(json!({
        "v":3,"source":{"graph":gate["graph"],"plan":gate["plan"],"run":gate["run"],"attempt":gate["attempt"]},
        "step":gate["next"],"linked":bound.len(),"batch":gate["batch"],"checks":checks,
        "tasks":bound,"restart":restart,"models":models,"promote":false,"authority":[]
    }))
}

pub(super) fn create(
    bin: &Path,
    graph: &Value,
    plan: &Value,
    gate: &Value,
    ids: &[String],
    restart: &Value,
    models: &Value,
) -> Result<Value> {
    if !bin.is_absolute() {
        return Err("manifest_binary".into());
    }
    let tasks = mapping(graph, plan, gate, ids)?;
    if tasks.is_empty() {
        return assemble(&tasks, &[], gate, restart, models);
    }
    let raw = super::session(bin, "0", &requests(&tasks)?)?;
    let rows = super::replies(&raw)?;
    assemble(&tasks, &rows, gate, restart, models)
}

#[cfg(test)]
mod tests {
    use super::*;

    const A: &str = "wtn-zyme#group.a";
    const B: &str = "wtn-zyme#group.b";
    const BOTH: &str = "wtn-zyme/tests/shared.rs";
    const ONE: &str = "wtn-zyme/tests/one.rs";

    fn sample() -> (Value, Value, Value, [String; 2]) {
        let graph = json!({"files":{(BOTH):[1],(ONE):[1]},"edges":[
            [A,"task_name","task/first"],[A,"checked_by",BOTH],
            [A,"requires","wtn-zyme#host_authority"],[A,"excludes","wtn-zyme#implicit_write"],
            [B,"task_name","task/second"],[B,"checked_by",ONE],[B,"checked_by",BOTH],
            [B,"requires","wtn-zyme#host_authority"],[B,"excludes","wtn-zyme#implicit_write"],
            [B,"requires",A],[A,"checked_by","wtn-zyme/tests/missing.rs"],[A,"checked_by","ci/unrelated"]
        ]});
        let plan = json!({"graph":"a".repeat(64),"current":[A,B],
            "backlog":[{"id":A,"after":null},{"id":B,"after":A}]});
        let gate = json!({"qualified":true,"graph":plan["graph"],"plan":"b".repeat(64),
            "run":0,"attempt":1,"next":10,"batch":{"action":"check","size":2}});
        (graph, plan, gate, [B.to_owned(), A.to_owned()])
    }

    fn replies() -> Vec<Value> {
        let mut rows = Vec::new();
        for (key, name) in [("group.b", "second"), ("group.a", "first")] {
            let spec = json!({"call":"task","args":["run",name,["value"]],
                "authority":"none","dispatch":false,"retry":false});
            let plan = json!(["plan", crate::hash(name.as_bytes()), 1, "pure"]);
            rows.push(json!([52,{"n":2,"data":[[1,key],spec]}]));
            rows.push(json!([52,{"n":2,"data":[plan,["require",0,"value",[[0,0,[]]]]]}]));
        }
        rows
    }

    #[test]
    fn preserves_id_order_and_only_sends_complete_inspection_pairs() -> Result<()> {
        let (graph, plan, gate, ids) = sample();
        let tasks = mapping(&graph, &plan, &gate, &ids)?;
        let calls = super::super::replies(&requests(&tasks)?)?;
        let expected = json!([
            [52,{"call":"find","args":["show",B],"remaining":1024,"tokens":768}],
            [52,{"call":"task","args":["needs","second"],"remaining":1024,"tokens":768}],
            [52,{"call":"find","args":["show",A],"remaining":1024,"tokens":768}],
            [52,{"call":"task","args":["needs","first"],"remaining":1024,"tokens":768}],
        ]);
        assert_eq!(Value::Array(calls), expected);
        let restart = json!({"dispatch":false,"promote":false,"retained":1});
        let models = json!([["proof/ledger/octets.smt2", "c".repeat(64)]]);
        let cp = assemble(&tasks, &replies(), &gate, &restart, &models)?;
        let expected = json!({
            "v":3,"source":{"graph":plan["graph"],"plan":gate["plan"],"run":0,"attempt":1},
            "step":10,"linked":2,"batch":gate["batch"],"checks":[ONE,BOTH],
            "tasks":[[B,"second",crate::hash(b"second"),[ONE,BOTH]],[A,"first",crate::hash(b"first"),[BOTH]]],
            "restart":restart,"models":models,"promote":false,"authority":[]
        });
        assert_eq!(cp, expected);
        Ok(())
    }

    #[test]
    fn collect_and_idle_emit_empty_checkpoints_without_invoking_a_child() -> Result<()> {
        let (graph, plan, mut gate, _) = sample();
        let bin = Path::new("/unused");
        for (action, size) in [("collect", 2), ("idle", 0)] {
            gate["batch"] = json!({"action":action,"size":size});
            if size == 0 {
                gate["next"] = Value::Null;
            }
            let cp = create(bin, &graph, &plan, &gate, &[], &json!({}), &json!([]))?;
            assert_eq!(cp["batch"], gate["batch"]);
            assert_eq!(cp["step"], gate["next"]);
            assert_eq!(cp["tasks"], json!([]));
            assert_eq!(cp["checks"], json!([]));
            assert_eq!(cp["linked"], 0);
        }
        Ok(())
    }

    #[test]
    fn missing_prerequisites_scope_files_and_ambiguous_tasks_fail_before_requests() {
        let (graph, plan, gate, ids) = sample();
        for i in [0, 1, 2, 3, 9] {
            let mut bad = graph.clone();
            bad["edges"].as_array_mut().unwrap().remove(i);
            assert!(mapping(&bad, &plan, &gate, &ids).is_err());
        }
        for name in ["first", "task/", "task/first"] {
            let mut bad = graph.clone();
            bad["edges"][4][2] = json!(name);
            assert!(mapping(&bad, &plan, &gate, &ids).is_err());
        }
        let mut bad = graph.clone();
        bad["edges"][10] = graph["edges"][0].clone();
        assert!(mapping(&bad, &plan, &gate, &ids).is_err());
        bad = graph.clone();
        bad["files"][BOTH] = Value::Null;
        assert!(mapping(&bad, &plan, &gate, &ids).is_err());
        let mut missing = plan.clone();
        missing["current"] = json!([A]);
        assert!(mapping(&graph, &missing, &gate, &ids).is_err());
        assert!(mapping(&graph, &plan, &gate, &[A.into(), A.into()]).is_err());
        for (field, value) in [
            ("qualified", json!(false)),
            ("graph", json!("wrong")),
            ("batch", Value::Null),
        ] {
            let mut bad = gate.clone();
            bad[field] = value;
            assert!(mapping(&graph, &plan, &bad, &ids).is_err());
        }
    }

    #[test]
    fn partial_reordered_or_effectful_replies_cannot_produce_a_manifest() -> Result<()> {
        let (graph, plan, gate, ids) = sample();
        let tasks = mapping(&graph, &plan, &gate, &ids)?;
        let reject = |rows: &[Value]| {
            assert!(assemble(&tasks, rows, &gate, &json!({}), &json!([])).is_err())
        };
        let rows = replies();
        reject(&rows[..3]);
        reject(&[rows.as_slice(), &rows[..1]].concat());
        let mut swapped = rows.clone();
        swapped.swap(0, 2);
        reject(&swapped);
        for (index, path, value) in [
            (0_usize, "/0", json!(51)),
            (0, "/1/n", json!(0)),
            (1, "/1/n", json!(3)),
            (0, "/1/data/1/authority", json!("host")),
            (0, "/1/data/1/dispatch", json!(true)),
            (0, "/1/data/1/retry", json!(true)),
            (0, "/1/data/1/call", json!("ledger")),
            (0, "/1/data/1/args/0", json!("scoped")),
            (0, "/1/data/1/args/1", json!("first")),
            (1, "/1/data/0/1", json!("A".repeat(64))),
            (1, "/1/data/0/3", json!("write")),
            (1, "/1/data/1/1", json!(1)),
            (1, "/1/data/1/2", json!("other")),
        ] {
            let mut bad = rows.clone();
            *bad[index].pointer_mut(path).unwrap() = value;
            reject(&bad);
        }
        for field in ["next", "fault"] {
            let mut bad = rows.clone();
            bad[3][1][field] = json!("incomplete");
            reject(&bad);
        }
        Ok(())
    }
}
