use super::*;

pub(super) fn describe(n: &Node) -> Option<[Value; 2]> {
    let spec = match n.key {
        "check_runner" => {
            use crate::actions::lane;
            return Some([
                json!({"wire":[55,10,["prior_check_sha","own_run","now_s"],"main_z0"],
                    "main_z0":["sha","run","attempt","job","host","created_s","queued_s","started_s","finished_s"],
                    "require":["native/check","main_push","latest_success","complete_job","bound_sha"],
                    "out":[55,10,"reason","wait_s","age_s","host_or_null",false,false]}),
                json!({"window_lt_s":lane::limit("window_s"),"queue_lt_s":lane::limit("queue_s"),
                    "reason":["aligned","revision","clock","expired","platform","queue"],"fallback":"auto",
                    "push":[lane::PAIRED,lane::LINUX],
                    "authority":[],"dispatch":false,"skip":[],"measurements_reused":false}),
            ]);
        }
        "claim_build" => {
            return Some([
                json!({"wire":[55,9,"producer","clock_or_consumer"],"clock":[["sha","run","attempt","platform","toolchain"],"s"],
                "out":[55,9,"ticket","reason","observed","compiler_reused",false],"read":["work","claim_build"],
                "case":["work",["claim_build","ticket"]],"dispatch":false,"ttl_s":3600}),
                json!({"row":["scope","s","role","digests","fresh_mask","total","fresh","bin"],"mask":["zyme","deals","lines"],
                "role":["bridge","claim"],"reason":["match","scope","clock","expired","digest","rebuilt","origin"],
                "authority":[],"measurements_reused":false,"always":"cargo_locked"}),
            ]);
        }
        "mcp_release" => {
            return Some([
                json!({"exe":"wtn-zyme-source","argv":[17,87],"dispatch":false,"requires":"trusted_host"}),
                json!({"suite":"ML-DSA-87","pins":["issuer_key_sha256","latest_message_sha256"],
                    "authority":[],"unsigned_mcp":false,"fallback":false}),
            ]);
        }
        "verified_snapshot" => {
            return Some([
                json!({"exe":"wtn-zyme-source","argv":[12,6,"main_sha","run","new_dir"],"source":"github_actions","requires":"explicit","dispatch":false}),
                json!({"bind":["current_main","exact_attempt","artifact_sha256","pins","checkpoint","gate","report"],"out":"receipt.json",
                "query":["query","mcp"],"executable_included":false,"mcp_requires":2296,"overwrite":false,"authority":[],"next":1656}),
            ]);
        }
        "push_range" => json!({
            "wire":[55,8,["before","head"],["[child,parent]"]],"edges":[1,crate::span::MAX],"order":"head_first","reject":["gap","merge","cycle","unknown"],
            "out":[55,8,"before","head","n","edges_sha256",false],"query":["work","push_range"],"cache":1577,"dispatch":false}),
        "original_build" => json!({
            "wire":[55,7,["wtn_sha","lock","tools","recipe","target"],["ticket|null","now_s","cached_pair|null"]],
            "out":[55,7,"key","reason",false],"ttl_s":3600,"read":["work","original"],"measurement_reuse":false,"dispatch":false}),
        _ => return None,
    };
    let detail = if n.key == "push_range" {
        let [a, b, c] = ["1", "2", "3"].map(|k| k.repeat(40));
        json!({"example":[55,8,[a,c],[[c,b],[b,a]]],"authority":[],"edge":["work",["push_range",0]]})
    } else {
        json!({
           "ticket":[["before_sha","run","attempt"],"artifact_id","zip_sha256","key","used_s",["wtn","wtn-trial"]],
           "reason":["match","no_receipt","identity","clock","expired","missing","changed"],
           "host":"verified_push_before","range":1632,"dispatch":false
        })
    };
    Some([spec, detail])
}
