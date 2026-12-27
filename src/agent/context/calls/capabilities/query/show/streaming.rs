use super::*;

pub(super) fn details(n: &Node) -> Option<Value> {
    Some(match n.kind {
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
