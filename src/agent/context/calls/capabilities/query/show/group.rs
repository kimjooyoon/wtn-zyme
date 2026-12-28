use super::*;

pub(super) fn bundle() -> Value {
    json!({
                "wire":[71,"rows"],"rows":[1,512,"[task_name,raw_args]"],"bytes":[262144,262144],
                "call":"task","args":["batch","rows"],"page":["[71,count,unique]","data*"],
                "out":[71,"unique","ordered_data[]"],"memo":"exact_row_this_batch_only",
                "inputs":"pure_task_name_edges","refs":false,"atomic":true,"dispatch":false,"retry":false})
}

pub(super) fn describe(n: &Node) -> Option<[Value; 2]> {
    let rows = match n.key {
        "preview_group_plan" => {
            let a = [1, 2, 1, 1];
            let b = [1, 2, 1, 2];
            let x = json!(["reader_reset", [a, b]]);
            let y = json!(["use_match", [a, b]]);
            [
                json!({"wire":[64,119,"pages","program_B","answer_B"],"pages":"[[name,args]*]*",
            "out":[64,119,["pages","program_B","answer_B"],["program_sha256","answer_sha256"],"frame|null",false],
            "batch":1602,"costs":1603,"same_step_per_page":true,"check":"ordered_71_bytes","dispatch":false,"authority":[]}),
                json!({"example":[64,119,[[x,x],[y,y]],512,1024],"next":[4],"over_budget":"null","implicit_execution":false}),
            ]
        }
        "preview_group" => [
            json!({"wire":[64,118,"pages_hex","slot_count","refs_hex","bank","reply_B"],
            "out":[64,118,"ordered_71_replies"],"plan":1601,"costs":1603,"window":1611,"pages":"u16le_step_u16le_count",
            "refs":"u8_if_slots_le_256_else_u16le","slots":"first_use","sharing":"arguments_only",
            "authority":[],"dispatch":false,"retry":false}),
            json!({"pages":[2,16],"rows_per_page":[1,512],"rows":4096,"cells":32768,"slots":8192,
                "page_B":262144,"expanded_B":1048576,"frame_B":262144,"reply_B":262144,"atomic":true}),
        ],
        "preview_window" => [
            json!({"op":118,"scope":"one_page","key":["step","first_use_slot_ids"],"prefix":crate::tranche::PREVIEW_PREFIX,"fresh":["query","grants"],"fallback":"retained","authority":[],"dispatch":false}),
            json!({"query":["work",["preview_window","family"]],"probe":[13,89],"raw":"/ledger/raw/columns/12","paired":["work",["pairs","preview_window","family",0]],"arms":["retained","window"],"shared_candidate":"preview_group","WTN_timed":false}),
        ],
        "preview_group_costs" => [
            json!({"query":["work","preview_group"],"probe":[13,87],
            "pairs":["work",["pairs","preview_group","family",0]],
            "arms":["prepared_pages",118],"pair_count":31,"limit_bp":300,"WTN_timed":false,
            "scope":"exact_resident_preview","authority":[],"promote":false,"dispatch":false,"retry":false}),
            json!({"emit":[13,88,"directory","graph_sha256","gate_sha256","platform","family","program_B","reply_B"],"next":["work","preview_group"],"fallback":"per_page","raw":"/ledger/raw/columns/11","sample":"prepared_input"}),
        ],
        _ => return None,
    };
    Some(rows)
}
