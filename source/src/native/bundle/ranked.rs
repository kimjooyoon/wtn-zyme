use super::{Result, Value, json, vectors};
use crate::{gate, hash, record::record};
use std::{collections::BTreeSet, io::Write, path::Path};

const MIB: u64 = 1 << 20;

fn read(dir: &Path, name: &str, limit: u64) -> Result<(Value, String)> {
    let wire = gate::read(dir.join(name).to_str().ok_or("vector_path")?, limit)?;
    Ok((record(&wire)?, hash(&wire)))
}

fn bind(dir: &Path, rows: &[Value]) -> Result<Value> {
    let (graph, gh) = read(dir, "62.json", 8 * MIB)?;
    let (plan, ph) = read(dir, "plan.json", 2 * MIB)?;
    let (gate, _) = read(dir, "gate.json", 2 * MIB)?;
    let (cp, _) = read(dir, "checkpoint.json", 2 * MIB)?;
    let source = json!({"graph":gh,"plan":ph,"run":gate["run"],"attempt":gate["attempt"]});
    if cp["source"] != source
        || cp["promote"] != false
        || cp["authority"] != json!([])
        || graph["ok"] != true
        || plan["graph"] != gh
        || gate["graph"] != gh
        || gate["plan"] != ph
        || gate["qualified"] != true
        || gate["run"].as_u64().is_none()
        || gate["attempt"].as_u64().unwrap_or(0) == 0
    {
        return Err("vector_origin".into());
    }
    bind_rows(&graph, &plan, rows)?;
    Ok(source)
}

fn bind_rows(graph: &Value, plan: &Value, rows: &[Value]) -> Result<()> {
    let edges = graph["edges"].as_array().ok_or("vector_edges")?;
    let actual: Vec<_> = edges.iter().filter(|e| e[1] == "task_name").collect();
    if actual.len() != rows.len() {
        return Err("vector_inventory".into());
    }
    let nodes = set(&graph["nodes"])?;
    let live = set(&plan["current"])?;
    let mut expected = BTreeSet::new();
    for (i, row) in rows.iter().enumerate() {
        let id = row[1].as_str().ok_or("vector_id")?;
        let op = format!("task/{}", row[2].as_str().ok_or("vector_op")?);
        if plan["sequence"][i] != id
            || !nodes.contains(id)
            || !nodes.contains(op.as_str())
            || !live.contains(id)
        {
            return Err("vector_unbound".into());
        }
        expected.insert((id, op));
    }
    for edge in actual {
        if edge.as_array().is_none_or(|e| e.len() != 3)
            || !expected.remove(&(
                edge[0].as_str().ok_or("vector_id")?,
                edge[2].as_str().ok_or("vector_task")?.to_owned(),
            ))
        {
            return Err("vector_relation".into());
        }
    }
    if !expected.is_empty() {
        return Err("vector_incomplete".into());
    }
    Ok(())
}

fn set(v: &Value) -> Result<BTreeSet<&str>> {
    v.as_array()
        .ok_or("vector_keys")?
        .iter()
        .map(|id| id.as_str().ok_or_else(|| "vector_key".into()))
        .collect()
}

fn frames(raw: &[u8]) -> Result<(Vec<Value>, Vec<u8>)> {
    let mut rows = Vec::new();
    let mut bytes = Vec::new();
    let wire = std::str::from_utf8(raw)?
        .strip_suffix('\n')
        .ok_or("vector_lf")?;
    for (i, line) in wire.split('\n').enumerate() {
        if i >= 2047 || line.len() > 262144 {
            return Err("vector_width".into());
        }
        let row = record(line.as_bytes())?;
        let prefix = format!("[{},{},{},", i + 1, row[1], row[2]);
        let rest = line.strip_prefix(&prefix).ok_or("vector_key")?;
        let mut stream = serde_json::Deserializer::from_str(rest).into_iter::<Value>();
        let args = stream.next().ok_or("vector_args")??;
        if !args.is_array() || args != row[3] {
            return Err("vector_input".into());
        }
        let original = rest[..stream.byte_offset()]
            .strip_suffix(']')
            .ok_or("vector_args")?;
        let name = &row[2];
        for (bad, suffix) in ["]", ",null]"].into_iter().enumerate() {
            let budget = vectors::allowance(i * 2 + bad);
            writeln!(
                bytes,
                r#"[52,{{"call":"task","args":["run",{name},{original}{suffix}],"tokens":4096,"remaining":{budget}}}]"#
            )?;
        }
        rows.push(row);
    }
    vectors::ranked(&rows)?;
    Ok((rows, bytes))
}

fn validate(rows: &[Value], answers: &[Value]) -> Result<()> {
    if answers.len() != 2 * rows.len() {
        return Err("vector_count".into());
    }
    for (i, v) in answers.iter().enumerate() {
        let expected = &rows[i / 2][4];
        if !vectors::matches(v, i, expected) {
            return Err(format!("vector_mismatch_{}", i + 1).into());
        }
    }
    Ok(())
}

fn checked(rows: &[Value], raw: &[u8]) -> Result<Vec<u8>> {
    let mut answers = Vec::new();
    for line in raw
        .strip_suffix(b"\n")
        .ok_or("vector_lf")?
        .split(|&b| b == b'\n')
    {
        if answers.len() == 2 * rows.len() || line.len() > 262144 {
            return Err("vector_frame".into());
        }
        answers.push(record(line)?);
    }
    validate(rows, &answers)?;
    let rejected = |v: &[Value]| -> Result<()> {
        if validate(rows, v).is_ok() {
            return Err("vector_control".into());
        }
        Ok(())
    };
    rejected(&answers[2..])?;
    answers.push(answers[0].clone());
    rejected(&answers)?;
    answers.pop();
    let keep = answers[0].clone();
    answers[0][1]["data"][0] = Value::Null;
    rejected(&answers)?;
    answers[0] = keep;
    let keep = answers[1].clone();
    answers[1][1]["fault"] = json!("other");
    rejected(&answers)?;
    answers[1] = answers[3].clone();
    rejected(&answers)?;
    answers[1] = keep;
    for value in &mut answers {
        let mut body = value[1].take();
        let object = body.as_object_mut().ok_or("vector_object")?;
        object.remove("left");
        object.remove("ref");
        *value = body;
    }
    let mut bytes = serde_json::to_vec(&answers)?;
    bytes.push(b'\n');
    Ok(bytes)
}

pub(in crate::native) fn run(bin: &Path, dir: &Path, cases: &str) -> Result<Value> {
    let raw = gate::read(cases, MIB)?;
    let (rows, requests) = frames(&raw)?;
    let source = bind(dir, &rows)?;
    let (_dir, mut command) = super::super::isolated(&bin.canonicalize()?, "0")?;
    let got =
        super::super::pipe::exchange(&mut command, &requests, rows.len() * 8192, "vector_child")?;
    let output = checked(&rows, &got)?;
    Ok(
        json!({"v":1,"source":source,"accepted":rows.len(),"rejected":rows.len(),"authority":"none","dispatch":false,"promote":false,
        "hashes":{"vectors":hash(&raw),"requests":hash(&requests),"responses":hash(&output)}}),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use wtn_zyme::Agent;

    #[test]
    fn pinned_requests_and_answers_match_the_ranked_transcript() -> Result<()> {
        let raw = crate::native::VECTORS;
        let (rows, frames) = frames(raw)?;
        let receipt = record(include_bytes!("../../../../ci/bulk.json"))?;
        let pins = &receipt["vectors"]["hashes"];
        assert_eq!(pins["vectors"], hash(raw));
        assert_eq!(pins["requests"], hash(&frames));
        let mut z = Agent::open(None).map_err(|_| "vector_agent")?;
        let mut bytes = Vec::new();
        for line in std::str::from_utf8(&frames)?.lines() {
            let request = record(line.as_bytes())?;
            let out = z.request(&request).map_err(|_| "vector_call")?;
            writeln!(bytes, "{out}")?;
        }
        let replies = checked(&rows, &bytes)?;
        assert_eq!(pins["responses"], hash(&replies));
        assert!(checked(&rows, &bytes[..bytes.len() - 1]).is_err());
        bytes.extend_from_within(..bytes.iter().position(|&b| b == b'\n').unwrap() + 1);
        assert!(checked(&rows, &bytes).is_err());
        Ok(())
    }

    #[test]
    fn exact_task_inventory_precedes_launch() {
        let rows = vec![json!([1, "A", "a"]), json!([2, "B", "b"])];
        let mut graph = json!({"nodes":["A","B","task/a","task/b"],
        "edges":[["B","task_name","task/b"],["A","task_name","task/a"],["B","other","A"]]});
        let mut plan = json!({"sequence":["A","B","C"],"current":["B","A"]});
        assert!(bind_rows(&graph, &plan, &rows).is_ok());
        for pointer in ["/edges/0/0", "/edges/1/2", "/nodes/1", "/edges/1/1"] {
            let mut bad = graph.clone();
            *bad.pointer_mut(pointer).unwrap() = json!("C");
            assert!(bind_rows(&bad, &plan, &rows).is_err());
        }
        plan["sequence"][1] = json!("A");
        assert!(bind_rows(&graph, &plan, &rows).is_err());
        plan["sequence"][1] = json!("B");
        graph["edges"][2] = graph["edges"][1].clone();
        assert!(bind_rows(&graph, &plan, &rows).is_err());
        graph["edges"][0] = graph["edges"][1].clone();
        graph["edges"].as_array_mut().unwrap().pop();
        assert!(bind_rows(&graph, &plan, &rows).is_err());
    }

    #[test]
    fn reject_unknown_duplicate_and_shifted_rows() {
        let raw = crate::native::VECTORS;
        for bad in [
            b"[]\n".as_slice(),
            b"[1,\"k\",\"op\",[{\"a\":0,\"a\":1}],[]]\n",
            &raw[1..],
            &raw[..raw.len() - 1],
        ] {
            assert!(frames(bad).is_err());
        }
    }
}
