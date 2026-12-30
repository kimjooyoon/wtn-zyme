use super::{Agent, Value, json, size};

#[test]
fn cached_row_fits_quoted_tokens_after_window_refill() {
    let mut a = Agent::open(None).unwrap();
    for left in [112, 999, 1000, 9999, 10000, 99999, 100000, 9999999, 1 << 24] {
        let q = json!({"remaining":left,"reserve":left-112,"tokens":112,"q":"ledger"});
        let page = a.tool(&q);
        let mut next = page["next"].clone();
        let quote = next["tokens"].as_u64().unwrap();
        let id = next["get"].as_u64().unwrap();
        assert!(size(&page) <= 112);
        for refill in [8192, 1 << 24] {
            next["remaining"] = json!(refill);
            next["reserve"] = json!(refill - quote);
            let out = a.tool(&next);
            assert_eq!(out["ref"], id, "{page} -> {out}");
            assert!(out["data"][0].is_object());
            let charged = refill - out["left"].as_u64().unwrap();
            assert!(size(&out) <= charged && charged <= quote);
        }
    }
}

fn pages(agent: &mut Agent, mut request: Value) -> Vec<Value> {
    let mut left = 16384_u64;
    request["remaining"] = json!(left);
    let mut rows = Vec::new();
    let mut header = None;
    loop {
        request["tokens"] = json!(256);
        let reply = agent.request(&json!([52, request])).unwrap();
        assert_eq!(reply[0], 52);
        let page = &reply[1];
        let after = page["left"].as_u64().unwrap();
        assert!(size(page) <= left - after && left - after <= 256);
        left = after;
        let id = page["ref"].as_u64().unwrap();
        let n = page["n"].as_u64().unwrap() as usize;
        assert_eq!(*header.get_or_insert((id, n)), (id, n));
        let part = page["data"].as_array().unwrap();
        assert!(!part.is_empty());
        if rows.is_empty() {
            assert!(part.len() < n);
        }
        rows.extend_from_slice(part);
        assert!(rows.len() <= n);
        if rows.len() == n {
            assert!(page.get("next").is_none());
            return rows;
        }
        assert_eq!(page["next"], json!({"get":id,"from":rows.len()}));
        request = page["next"].clone();
    }
}

#[test]
fn paged_tool_links_preserve_match_order_without_recording_usage() {
    let mut agent = Agent::open(None).unwrap();
    let term = "scope";
    let links = pages(&mut agent, json!({"call":"find","args":[9,term]}));
    let hits = pages(&mut agent, json!({"call":"task","args":["match",term]}));
    assert_eq!(links.len(), hits.len());
    let mut names = std::collections::BTreeSet::new();
    for (link, hit) in links.iter().zip(&hits) {
        let name = hit[1].as_str().unwrap();
        assert!(names.insert(name));
        assert_eq!(hit, &json!(["terms", name, ["needs", name]]));
        assert_eq!(
            link,
            &json!([1395,hit[0],name,{"call":"task","args":hit[2]}])
        );
    }
    assert_eq!(
        agent.tool(&json!({"call":"task","args":["recent"],"tokens":256}))["data"],
        json!([])
    );
    assert_eq!(agent.tool(&json!({"tokens":256}))["data"], json!(["find"]));
}
