use super::*;

pub(super) fn more(key: &str) -> Vec<Value> {
    if key == "resale_totals" {
        return vec![json!({
            "host":["WTN_RESALE_EVIDENCE=1","wtn-trial","sum","resale"],
            "field":"resale_evidence","scope":"single_operator","v":1,
            "drop":["model","operator"],"authority":[],"consumption":false
        })];
    }
    if key == "cargo_footprint" {
        return vec![json!({
            "row":["state","files","allocated_B"],"offset":["total","eligible","root_other"],
            "pairs":[".fingerprint","build","incremental","deps","examples"],
            "layout":["generated","other"],"base":[1,14],"ttl_s":3600,
            "authority":[],"sweep":false
        })];
    }
    if key != "external_listed" {
        return Vec::new();
    }
    vec![
        json!({"first":["need","listed0","listed1","external0","external1"],
            "out":[65,6,"digest","summary|null","flags","same_cap","plan|null",false,false],
            "summary":[["up","down","equal"],"net_saved","unknown","omitted"],
            "flags":[[1,"absent"],[2,"unknown"],[4,"omitted"],[8,"increased"]]}),
        json!({"plan":[65,3,"needs64hex","names"],"hold_mask":7,"next":"quotes",
            "requires":["fresh_guard","fresh_quote_id","unchanged_scope"],
            "evidence":["sh","ci/record.sh","run","external"]}),
    ]
}

pub(super) fn details(n: &Node) -> Option<Value> {
    Some(match n.kind {
        Wire(62) if n.key == "resale_totals" => json!({
            "wire":[62,17,["model_totals"],"operator_total"],"groups":[0,512],
            "out":[62,17,"groups",["both","first_only","second_only","neither","unknown"],
                ["failed","invalid","void"],"unverified",false],"dispatch":false}),
        Wire(62) if n.key == "cargo_footprint" => json!({
            "argv":[21,4],"wire":[62,16,"rows27"],"profiles":[1,14],
            "out":[62,16,"enrolled","debug","release",false],
            "profile":["state","[files,allocated_B,idle_files,idle_B,[top_row,B]?]?"],
            "state":["missing","recent","busy","idle",null,"unsafe","unknown"],
            "basis":"unshared_blocks","dispatch":false}),
        Wire(65) if n.key == "external_listed" => json!({
            "wire":[65,6,["needs64hex","deals64hex"],"cap","diff.external_listed|null"],
            "source":["needs","diff","external_listed"],"scope":"listed_less_owned",
            "max":[50,1000000000],
            "authority":[],"dispatch":false,"retry":false}),
        Wire(71) if n.key == "stream_bundle" => json!({
            "wire":[71,"rows"],"scope":"pure_ordered_preview","argv":[0],
            "prefix":"[71,[","fallback":"typed","rows":[1,512],"bytes":[262144,262144],
            "reply":"atomic","comparison":[62,15],"refs":false,"dispatch":false,"retry":false}),
        Wire(62) if n.key == "stream_costs" => json!({
            "wire":[62,15,"samples"],"lookup":["batch","stream",2048],
            "scope":"same_batch_bytes","argv":[[22],[0]],"choice":"index_per_subject",
            "subjects":["all","shared","single"],"pairs":31,"limit_bp":300,"dispatch":false}),
        Wire(55) if n.key == "ci_recent" => json!({
            "wire":[55,5,"scope688","observation688","history|null"],"ttl_s":3600,
            "history":["key","created_s","start_s","checked_s","sha256x4"],
            "out":[55,5,"request688","result688","renewed",false],"measurements_reused":0,"dispatch":false}),
        _ => return None,
    })
}
