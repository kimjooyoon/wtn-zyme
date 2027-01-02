use super::*;
use wtn_zyme::{Agent, credit::history};

const FROZEN: &str = "proof/credit/Frozen.lean";

fn model(fresh: Option<&Path>) -> Result<&'static str> {
    let (_, count, pin) = wtn_zyme::blood_scopes()
        .find(|s| s.0 == "credit")
        .ok_or("credit_group")?;
    let mut files = vec![];
    for path in [MODEL, FROZEN] {
        let hash = digest(Path::new(path))?;
        if !wtn_zyme::blood_sources().any(|m| m == (path, hash.as_str())) {
            return Err("credit_model".into());
        }
        files.push(json!([path, hash]));
    }
    if let Some(dir) = fresh {
        let index = evidence::index(dir, pin)?;
        if index["scope"] != "credit"
            || index["sources"].as_array() != Some(&files)
            || roots(&index)?.len() != count
        {
            return Err("credit_scope".into());
        }
    }
    Ok(pin)
}

fn rule(base: &Path) -> Result<String> {
    let mut hashes = digest(&base.join("native/Cargo.lock"))?;
    for name in [
        "effects",
        "discovery",
        "discovery_policy",
        "review",
        "review_rule",
        "readback",
    ] {
        hashes.push_str(&digest(&base.join("credit").join(format!("{name}.rs")))?);
    }
    Ok(sha(hashes.as_bytes()))
}

fn expected(rule: &str) -> Result<Value> {
    let budget = [1, 100, 200, 2, 285];
    let row = [1, 2, 2, 3, 1, 1, 31];
    let script = json!([
        [0, 1, 0],
        [0, 1, 0],
        [2, 2, 1],
        [2, 2, 1],
        [1, 3, 1],
        [1, 3, 1],
        [6, 0, 1],
        [7, 0],
        [4, 1],
        [5, 2],
        [7, 0],
        [6, 0, 1],
        [7, 0],
        [3, 4, 1, 2, 3],
        [3, 4, 1, 2, 3],
        [6, 0, 1],
        [7, 0]
    ]);
    let ops = parse(&script).map_err(|_| "credit_input")?;
    let h = history(budget, &[], row, &ops).map_err(|_| "credit_program")?;
    let preview = Agent::preview_task(&json!("credit_history"), &json!([budget, [], row, script]))
        .map_err(|_| "credit_agent")?;
    let p = h.preview();
    if preview != json!([{"preview":p,"dispatch":false,"authority":"none"}])
        || p["first"] != "would_record"
        || p["repeat"] != "prior"
        || h.steps().iter().map(|r| r.code).ne(*b"+=+=+=@ovv?@o+=@r")
    {
        return Err("credit_steps".into());
    }
    Ok(
        json!({"synthetic":p["synthetic"],"active":false,"basis":"private_process_fixture","rule_sha256":rule,
        "fields":["original","highest_seen","status"],"views":[h.view(0),h.view(9),h.view(10)],
        "fix_fields":["revision","review","links","dispute"],"fix_views":[h.fix(8),h.fix(13),h.fix(17)],
        "stale_fix":h.fix(11),"offline_current":p["current"],
        "amounts":["gross","fee","net"],"recorded":p["gross_fee_net"],"links":h.steps().last().ok_or("credit_links")?.links,
        "annotation_delta":p["balance_delta"],"repeat_delta":0,"holder_control":p["holder_control"],"native_credit":p["native_credit"],
        "spend_required":false,"authority":[],"retry":p["retry"]}),
    )
}

fn compare(observed: &[u8], answer: &Value) -> Result<()> {
    let mut wire = serde_json::to_vec(answer)?;
    wire.push(b'\n');
    if wire != observed {
        return Err("credit_history_wire".into());
    }
    Ok(())
}

pub(super) fn check(base: &Path, fresh: Option<&Path>) -> Result<Value> {
    if fs::read_to_string(base.join("wtn-revision"))?.trim_end() != REFERENCE {
        return Err("credit_revision".into());
    }
    let pin = model(fresh)?;
    let rule = rule(base)?;
    let answer = expected(&rule)?;
    let raw = fs::read(base.join("wtn-history"))?;
    compare(&raw, &answer)?;
    Ok(
        json!({"v":1,"task":"credit_history","wtn":REFERENCE,"argv":["wtn-credit","discovery","history"],
        "rule":rule,"index":pin,"implementation":sha(include_bytes!("../../src/credit.rs")),
        "bytes":raw.len(),"sha256":sha(&raw),"equivalent":true,"recorded":answer["recorded"],
        "views":answer["views"],"fix_views":answer["fix_views"],"stale_fix":answer["stale_fix"],
        "annotation_delta":answer["annotation_delta"],"repeat_delta":answer["repeat_delta"],
        "synthetic":true,"active":false,"retry":false,"authority":[]}),
    )
}

#[test]
fn every_byte_including_holds_is_bound() {
    let expected = expected("sample").unwrap();
    let mut raw = serde_json::to_vec(&expected).unwrap();
    raw.push(b'\n');
    compare(&raw, &expected).unwrap();
    for (key, value) in [
        ("active", json!(true)),
        ("retry", json!(true)),
        ("recorded", json!([100, 4, 96])),
        ("rule_sha256", json!("other")),
        ("views", json!([])),
        ("stale_fix", json!([1, 1, 3, "open"])),
        ("annotation_delta", json!(1)),
        ("repeat_delta", json!(1)),
    ] {
        let mut altered = expected.clone();
        altered[key] = value;
        assert!(compare(&raw, &altered).is_err());
    }
    raw.push(b'\n');
    assert!(compare(&raw, &expected).is_err());
}
