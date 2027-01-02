use super::*;
use crate::{hash, plan};
use std::sync::OnceLock;

pub(crate) const EDGE: &str = "projection_name";

pub(crate) fn gates() -> [Value; 15] {
    [
        gate(
            "checkpoint.program",
            "pq_ir",
            "WTN counter and time programs without signature or authority checks",
        ),
        gate(
            "checkpoint.advance",
            "pq_advance",
            "filter counters only before pq-floor advance",
        ),
        gate(
            "checkpoint.observe",
            "pq_window",
            "filter expiry only before pq-observe",
        ),
        gate("checkpoint.cutover", "pq_cutover", "inventory_only"),
        gate(
            "checkpoint.handover",
            "pq_handover",
            "reported_fields_only_no_authority",
        ),
        gate(
            "checkpoint.custody",
            "pq_custody",
            "retained_opening_report_only",
        ),
        gate("checkpoint.floor_program", "pq_floor_ir", "predicate_only"),
        gate("checkpoint.floor", "pq_floor", "no_write_or_authority"),
        gate(
            "checkpoint.floor_trace",
            "pq_floor_trace",
            "serial_lost_ack_hold",
        ),
        gate("checkpoint.rekey", "pq_rekey", "discovery_only"),
        gate("checkpoint.succession", "pq_succession", "read_prefix_only"),
        gate(
            "checkpoint.origins",
            "pq_floor_match",
            "synthetic_origins_no_retry",
        ),
        gate(
            "reward.receipt_program",
            "receipt_ir",
            "synthetic_record_only",
        ),
        gate(
            "reward.receipt_log",
            "receipt_log",
            "synthetic_history_no_settlement",
        ),
        gate(
            "reward.credit_history",
            "credit_history",
            "synthetic_frozen_amounts",
        ),
    ]
}

fn gate(key: &str, op: &str, scope: &str) -> Value {
    json!([
        "lookup",
        key,
        ["find", ["show", format!("wtn-zyme#{key}")]],
        ["preview", [op, null]],
        scope
    ])
}

fn fixtures() -> Option<&'static [Value; 26]> {
    static SET: OnceLock<Option<[Value; 26]>> = OnceLock::new();
    SET.get_or_init(|| {
        let args = json!([1]);
        let ir = Agent::preview_task(&json!("review_ir"), &args).ok()?;
        if hash(&serde_json::to_vec(&ir).ok()?) != "df9285e9cc5e24a42475c4bf83fef7b653986279249f7192d6f5c853c5187b8d" {
            return None;
        }
        let discovery = Agent::preview_task(&json!("discovery_ir"), &args).ok()?;
        if hash(&serde_json::to_vec(&discovery).ok()?) != "47f9a7c1db7436604b317615530383daf4bfd35ee2da2b0a778cef6df09a473f" {
            return None;
        }
        let pair=Agent::preview_task(&json!("pair_ir"),&args).ok()?;
        if hash(&serde_json::to_vec(&pair).ok()?) != "fa0846f56172bcf0e7fb271774ac6652220561e6b5518d29d86600ef3f49cf9a" {
            return None;
        }
        let mut batch = json!([[33,47,51],[5,106,106,1,106],[],[[16,20,3,4,90,90,31],[16,21,6,4,2,1,31],[17,22,6,4,7,7,31]]]);
        let basis = json!([1,[33,47,51],[90,2,7],"768733dc1a9cbcf1256ad114381313842281a6b754a7d50bb5c933fce370912d"]);
        let ordered = batch.clone();
        batch[3].as_array_mut()?.reverse();
        batch.as_array_mut()?.push(basis.clone());
        let gates=Agent::preview_task(&json!("pq_ir"),&args).ok()?;
        if hash(&serde_json::to_vec(&gates).ok()?) != "b28dde05439e8355178fe8ea099c2b889936b08c71ed16c63f4da2c657dc76db" {
            return None;
        }
        let floor=Agent::preview_task(&json!("pq_floor_ir"),&args).ok()?;
        let cutover=Agent::preview_task(&json!("pq_cutover"),&json!([0])).ok()?;
        if hash(&serde_json::to_vec(&floor).ok()?) != "ef6683b7abb77b05beecaf2207a556b42da839e86717876daa34b8a1e478af13"
            || hash(&serde_json::to_vec(&cutover).ok()?) != "0f71d3aa07def923d8957034deddc642c71cc36f868c03e5f2415aff032c7e90"{
            return None;
        }
        let statuses=|codes:&str|json!([{"authority":"none","dispatch":false,"preview":{"codes":codes,"current":null,"verified":false,"retry":false}}]);
        Some([
            json!([null,"wtn-zyme#proof.blood","blood_lean",[0],
            [{"authority":"none","dispatch":false,"preview":{"argv":["cargo","run","--offline","--locked","--quiet","--example","blood"],
            "kernel":wtn_zyme::BLOOD_LEAN_REVISION,"engine":"blood-lean","frontend":"Lean 4.34.1"}}]]),
            json!([null,"wtn-zyme#checkpoint.succession","pq_succession",[0],
            [{"authority":"none","dispatch":false,"preview":{"argv":["wtn-asset","pq"],"wtn":"d4c2684c27a299b9b949efef13f4a07cfe0a5c04","id":"wtn.native.pq-succession.1",
              "pointer":"/transition/floor/succession","sha256":"69787387524c793b5f34b86dc9be224a49f2872bd58de6797f95a531dcbd16de","hold_exit":2,
              "verified":false,"current":null,"ready":false,"activation":false,"sign":false,"retry":false,"write":false,"authority":[]}}]]),
            json!([null,"wtn-zyme#checkpoint.rekey","pq_rekey",[0],
            [{"authority":"none","dispatch":false,"preview":{"argv":["wtn-asset","pq"],"wtn":"abbf873084da585d46ea3f329dd47133e9c3e351","id":"wtn.native.pq-rekey.1",
              "pointer":"/transition/floor/observe/rekey","sha256":"7688adef74a49d4413564522daeb29effcfe2b04734df18a4fad643fae1849ef","hold_exit":2,
              "verified":false,"current":null,"ready":false,"activation":false,"sign":false,"retry":false,"write":false,"authority":[]}}]]),
            json!([null,"wtn-zyme#checkpoint.custody","pq_custody",[0],
            [{"authority":"none","dispatch":false,"preview":{"argv":["wtn-asset","pq"],"wtn":"f85de2e8b9e6492b1b424c934759cb54342fa7be","id":"wtn.native.pq-custody.1",
              "pointer":"/transition/floor/custody","sha256":"de15e3714eff1d2d67a3c3d4772ba3ac6502e2216e98eb9e41472450342cb660","hold_exit":2,
              "verified":false,"current":null,"ready":false,"activation":false,"sign":false,"retry":false,"write":false,"authority":[]}}]]),
            json!([null,"wtn-zyme#checkpoint.handover","pq_handover",[0],
            [{"authority":"none","dispatch":false,"preview":{"argv":["wtn-asset","pq"],"wtn":"f85de2e8b9e6492b1b424c934759cb54342fa7be","id":"wtn.native.pq-handover.1",
              "pointer":"/transition/floor/handover","sha256":"54067122ca9e741d7d72c947c81b2650a26218fce662eae0fac9d6e13d7671f6","hold_exit":2,
              "verified":false,"current":null,"ready":false,"activation":false,"sign":false,"retry":false,"write":false,"authority":[]}}]]),
            json!([null,"wtn-zyme#checkpoint.cutover","pq_cutover",[0],cutover]),
            json!([null,"wtn-zyme#reward.credit_history","credit_history",
                [[1,100,200,2,285],[],[1,2,2,3,1,1,31],[[0,1,0],[2,2,1],[6,0,1],[7,0]]],
                [{"authority":"none","dispatch":false,"preview":{"first":"would_record","repeat":"prior",
                 "gross_fee_net":[100,5,95],"view":[1,1,"same"],"fix":[1,1,2,"open"],
                 "synthetic":true,"balance_delta":0,"native_credit":null,"holder_control":null,"current":null,"retry":false}}]]),
            json!([null,"wtn-zyme#reward.receipt_program","receipt_ir",[2],
                [{"authority":"none","dispatch":false,"preview":{
                    "codes":"x refused = duplicate + appended v revision @ marked ? unknown n none o open r resolved e exact c id conflict",
                    "last":["fix if read","review","links"],"invalidate":"append or revision","links":64,"steps":256,
                    "verified":false,"authority":[],"select":["receipt_ir",3]}}]]),
            json!([null,"wtn-zyme#reward.receipt_log","receipt_log",[[[0,1,0],[6,0,1],[7,0],[2,2,1],[7,0],
                [6,0,1],[8,2,2,1,1],[8,2,2,1,2],[8,2,3,1,1],[7,0]]],
                [{"authority":"none","dispatch":false,"preview":{"codes":"+@n+?@ec?o","last":[1,1,2],
                    "sim":true,"current":null,"verified":false,"balance_delta":0,"retry":false}}]]),
            json!([null,"wtn-zyme#checkpoint.origins","pq_floor_match",
                [[[2,1,4,5,0,1,2],[3,2,6,7,1,4,5]],[[0,1,0],[2,2,1],[1,2,0]],".?"],
                [{"authority":"none","dispatch":false,"preview":{"starts":"00000000000000003",
                    "ends":null,"first_empty":null,"unknown":[1,1,2],"scope":"synthetic",
                    "current":null,"verified":false,"retry":false}}]]),
            json!([null,"wtn-zyme#checkpoint.floor_program","pq_floor_ir",args,floor]),
            json!([null,"wtn-zyme#checkpoint.floor_trace","pq_floor_trace",
                [1,[[2,1,4,5,0,1,2],[3,2,6,7,1,4,5],[3,2,8,9,1,4,5]],[[2,2,0],[2,3,0],[1,3,0],[1,2,0]]],
                [{"authority":"none","dispatch":false,"preview":{"codes":"7436","stored":2,"unknown":null,
                    "scope":"synthetic","current":null,"verified":false,"retry":false}}]]),
            json!([null,"wtn-zyme#checkpoint.floor","pq_floor",[[[2,1,0,1,1,1,2,0,3,1],[2,1,0,1,1,1,3,1,3,1],[1,1,1,0,0,0,3,1,3,1]]],statuses("746")]),
            json!([null,"wtn-zyme#checkpoint.program","pq_ir",args,gates]),
            json!([null,"wtn-zyme#checkpoint.advance","pq_advance",[[[1,0,2,1],[1,0,3,1]]],statuses("10")]),
            json!([null,"wtn-zyme#checkpoint.observe","pq_window",[[[10,11,20,19,9],[10,11,20,19,10],[u64::MAX,0,1,0,0]]],statuses("102")]),
            json!([null,"wtn-zyme#reward.discovery_basis","discovery_basis",ordered,[{"authority":"none","dispatch":false,"preview":basis}]]),
            json!([null,"wtn-zyme#reward.discovery_replay","discovery_replay",batch,[{"authority":"none","dispatch":false,"preview":["synthetic","302","010",106,6,100,false]}]]),
            json!([null,"wtn-zyme#reward.discovery_order","discovery_order",[[5,106,106,1,106],[],[[1,2,3,4,7,7,31],[1,8,3,4,7,7,31],[8,9,6,4,7,7,31]]],[{"authority":"none","dispatch":false,"preview":["synthetic","312",106,6,100,false]}]]),
            json!([null,"wtn-zyme#reward.evidence_program","pair_ir",args,pair]),
            json!([null,"wtn-zyme#reward.evidence_pair","discovery_pair",[[1,2,3],[5,4,6,7,8,9,10,11],[5,3,6,7,8,12,10,13]],[{"authority":"none","dispatch":false,"preview":["apart","same","overlap",[]]}]]),
            json!([null,"wtn-zyme#reward.discovery_program","discovery_ir",args,discovery]),
            json!([null,"wtn-zyme#reward.discovery_check","discovery_check",[[1,2,3,4,7,7],31,[5,106,106,1,106],[]],[{"authority":"none","dispatch":false,"preview":{"decision":"would_record","fee":6,"gross":106,"net":100,"retry":false,"scope":"synthetic"}}]]),
            json!([null,"wtn-zyme#reward.review_revision","review_step",["read",[1,2,3],[1,2,1]],[{"authority":"none","dispatch":false,"preview":["hold","revision"]}]]),
            json!([null,"wtn-zyme#reward.review_program","review_ir",args,ir]),
            json!([null,"wtn-zyme#reward.review_batch","review_batch",[[[0,1,2,3,1,2,1],[2,1,2,4,1,2,4]]],[{"authority":"none","dispatch":false,"preview":{"values":[0,5],"fused":true,"retry":false}}]])
        ])
    }).as_ref()
}

pub(crate) fn sample(id: &str) -> Option<&'static Value> {
    fixtures()?.iter().find(|v| v[1] == id)
}

pub(super) fn relation(id: &str, task: &str) -> Result<&'static str> {
    if plan::catalog().items.contains_key(id) {
        return Ok("task_name");
    }
    let row = sample(id).ok_or("projection_unregistered")?;
    if task.strip_prefix("task/") != row[2].as_str() {
        return Err("projection_name".into());
    }
    Ok(EDGE)
}

pub(crate) fn verify(data: &Data) -> Result<()> {
    let mut expected = BTreeSet::new();
    let mut names = BTreeSet::new();
    let mut pairs = BTreeSet::new();
    for (i, s) in include_str!("../../../ci/vectors.jsonl")
        .lines()
        .enumerate()
    {
        let row: Value = serde_json::from_str(s)?;
        let key = row[1].as_str().ok_or("vector_id")?;
        let op = row[2].as_str().ok_or("vector_name")?;
        if row[0] != i + 1
            || plan::catalog().order.get(i).map(String::as_str) != Some(key)
            || !names.insert(op.to_owned())
        {
            return Err("vector_order".into());
        }
        expected.insert((key.to_owned(), "task_name".to_owned(), format!("task/{op}")));
    }
    let mut agent = Agent::open(None).map_err(|_| "projection_agent")?;
    for row in fixtures().ok_or("projection_pin")? {
        let key = row[1].as_str().ok_or("projection_id")?;
        let op = row[2].as_str().ok_or("projection_op")?;
        if plan::catalog().items.contains_key(key) || !names.insert(op.to_owned()) {
            return Err("projection_overlap".into());
        }
        let node = format!("task/{op}");
        expected.insert((key.to_owned(), EDGE.to_owned(), node.clone()));
        if !data.nodes.contains(key) || !data.nodes.contains(&node) {
            return Err("projection_node".into());
        }
        let call = |args: &Value| json!({"call":"task","args":["run",op,args],"tokens":4096,"remaining":8192});
        let mut args = row[3].clone();
        let value = agent.tool(&call(&args));
        if value["data"] != row[4]
            || value["n"] != 1
            || value.get("next").is_some()
            || value.get("fault").is_some()
            || value["ref"].as_u64().unwrap_or_default() == 0
            || !pairs.insert(key)
        {
            return Err("projection_output".into());
        }
        args.as_array_mut()
            .ok_or("projection_input")?
            .push(Value::Null);
        let mut bad = agent.tool(&call(&args));
        bad.as_object_mut()
            .ok_or("projection_reply")?
            .remove("left");
        if bad != json!({"at":0,"fault":"shape","next":{"q":"task"}}) {
            return Err("projection_shape".into());
        }
    }
    let actual = data
        .edges
        .iter()
        .filter(|(_, r, _)| matches!(r.as_str(), "task_name" | EDGE));
    if !actual.eq(expected.iter()) {
        return Err("task_inventory".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_task_maps_to_one_rank_or_one_pinned_projection() {
        let mut agent = Agent::open(None).unwrap();
        let mut g = Graph::default();
        g.repos.insert("wtn-zyme".into(), "0".repeat(40));
        for (key, kind) in Agent::source_features().unwrap() {
            let id = format!("wtn-zyme#{key}");
            let Some(task) = inspect(&mut agent, &id, key, kind).unwrap() else {
                continue;
            };
            g.data.nodes.extend([id.clone(), task.clone()]);
            g.data
                .link("wtn-zyme#zyme", &format!("feature.{kind}"), &id);
            g.data.link(&id, relation(&id, &task).unwrap(), &task);
        }
        verify(&g.data).unwrap();
        g.inventory = crate::inventory::Inventory::collect(&g);
        for row in fixtures().unwrap() {
            let id = row[1].as_str().unwrap();
            let name = row[2].as_str().unwrap();
            let route = g.lookup(&row[2]).unwrap();
            assert!(route.contains(&json!(["preview", name])));
            for key in [name, id] {
                let data = g.preview(&json!([key, null])).unwrap();
                assert_eq!(data, vec![json!(["result", name, row[4]])]);
            }
            let edge = (id.to_owned(), EDGE.to_owned(), format!("task/{name}"));
            assert!(g.data.edges.remove(&edge));
            assert!(verify(&g.data).is_err());
            g.data.edges.insert(edge);
        }
        assert!(relation("wtn-zyme#other", "task/review_ir").is_err());
        assert!(relation("wtn-zyme#reward.review_revision", "task/review_ir").is_err());
        let ranked = g
            .data
            .edges
            .iter()
            .find(|r| r.1 == "task_name")
            .unwrap()
            .clone();
        g.data.edges.remove(&ranked);
        assert!(verify(&g.data).is_err());
        g.data.edges.insert(ranked);
        g.data.link(
            "wtn-zyme#reward.review_program",
            "task_name",
            "task/review_ir",
        );
        assert!(verify(&g.data).is_err());
    }
}
