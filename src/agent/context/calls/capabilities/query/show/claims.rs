use super::*;

pub(super) fn details(n: &Node) -> Option<Value> {
    Some(match n.kind {
        Wire(63) if n.key == "claim_profile" => json!({
            "call":"task","args":["claim","mask?","sha256?"],"origin":["claim"],"host":743,
            "mask":736,"out":735,"why":742,"dispatch":false,"retry":false}),
        Wire(63) if n.key == "claim_cause" => json!({
            "call":"task","args":["claim","717|727","window0|1","base","sha256?"],
            "base":[[0,"WTN717"],[1,"WTN727"],[717,"vs727"]],"out":["base","actual","limits","failed_bits"],
            "bits":["p50_ns","p95_ns","peak_B","exe_B"],"host":743,"dispatch":false,"retry":false}),
        Contract if n.key == "claim_profile_cost" => json!({
            "scope":"same_zyme_mcp_startup_calls","record":["sh","ci/record.sh","run","supply"],
            "path":"claims.profile","calls":[1,64],"samples":[2,20,5],"includes":"file_load",
            "fields":["p50_ns","p95_ns","peak_B","stdin_plus_profile_B"],"dispatch":false}),
        Rule if n.key == "claim_origin" => json!({
            "host":["sh","ci/claim-profile.sh","pin","run_id","dir"],"argv":[17,741,"sha256","file"],
            "scope":"observed_host_trial_only","source":["sha","run?","attempt?"],"trust":"host","dispatch":false,"retry":false}),
        Wire(67) if n.key == "claim_prefer" => json!({
            "task":"claim_prefer","in":[67,5,"mask",["split678","session678"]],"pair":["request","reply"],
            "out":[67,5,"winner","mask","flags","delta","seal",false],"rule":736,"cached":741,"dispatch":false,"retry":false}),
        Rule if n.key == "claim_preference" => json!({
            "mask":[[1,717],[2,727]],"fallback":0,"trusted":"same_run_host","both":[97,103,103,97],
            "session_vs_split":[97,103,103,100],"matched":"scope_exe_output","dispatch":false,"retry":false}),
        Rule if n.key == "claim_window" => json!({
            "argv":[96,"dir","rev","canonical_policy723","ceiling603"],"ceiling":[259,"actor","actor","lo","hi",0,0,"budget","each","jobs"],
            "stdout":["draft715","page716*","added","balance"],"pages":"pinned","dispatch":false,"retry":false}),
        Wire(64) if n.key == "claim_seal" => json!({
            "task":["claim_seal",["draft715","approved_tag","exact_grant603"]],"wire":[64,95],
            "out":[64,"header","cost","frame"],"frame":[92,"tag","grant"],"task_out":["cost","frame"],"host":727,"dispatch":false,"retry":false}),
        Bridge(96, mode) => {
            json!({"bridge":96,"mode":mode,"bin":"wtn-zyme-claim","argv":728,"stdin":"host_only",
            "lf_max_B":192,"page":[94,"at","1..32"],"max_pages":2048,"terminal":[726,"EOF"],
            "fault19":"stale","fault21":"uncertain","dispatch":false,"retry":false})
        }
        Rule if n.key == "claim_budget" => json!({
                "policy":["actor","kind","lo","hi","budget","each","jobs"],"kind":["open","assigned_to_actor","both"],
                "order":["bond","id"],"only":"plain_not_self","goal":"max_count_min_total","empty":7,"dispatch":false,"retry":false}),
        Wire(64) if n.key == "claim_pick" => json!({
                "task":"claim_pick","in":[64,90,"rev",723,"available","[id,bond,assigned01][]"],
                "out":[64,90,"header",[723,"terms","need","[eligible,assigned,cap,next,write_B]"]],"dispatch":false,"retry":false}),
        Wire(64) if n.key == "claim_review" => json!({
                "task":["claim_review",["draft715","approved_tag","grant603"]],"wire":[64,91],"host":717,"task_out":["header","cost"],
                "out":[64,"header","cost","frame"],"dispatch":false,"retry":false}),
        Bridge(90, mode) => json!({"bridge":90,"mode":mode,"bin":"wtn-zyme-claim",
                "argv":[90,"dir","rev64","limits603"],"mask":3,"in":723,"out":713,"inspect":716,"next":714,"dispatch":false,"retry":false}),
        Bridge(94, mode) => json!({"bridge":94,"mode":mode,"bin":"wtn-zyme-claim",
                "argv":[94,"dir","rev64","limits603"],"mask":3,"in":["draft715","at","1..32"],
                "out":[64,94,"tag","at","rows713","next?"],"dispatch":false,"retry":false}),
        Bridge(92, mode) => json!({"bridge":92,"mode":mode,"bin":"wtn-zyme-claim",
                "argv":[92,"dir","rev64","approved_tag","grant603"],"mask":259,"in":"canonical_draft715",
                "out":["added","balance"],"fault21":"uncertain","dispatch":false,"retry":false}),
        Contract if n.key == "claim_pipeline" => json!({
                "extend":678,"scope_last":[[84,"exe","2x25x3"],[88,"2x25x2"],[90,"3","2"],[96,"3","1"]],"order":[[706,705,707],[706,712],[715,717],[727]],
                "ns":"sum","rss_B":"max","exe_B":"unique_sum","approval":"external","dispatch":false,"retry":false}),
        Contract if n.key == "claim_pair" => json!({
                "evidence":"55.json#/claims","processes":[["add","snapshot"],[679,707,712,717,727]],"equal":["initial","ledger","stdout"],
                "ns":"sum","rss_B":"max","gate":[97,103,103,97],"windows":2,"next":678,"dispatch":false,"retry":false}),
        Wire(67) if n.key == "claim_route" => json!({
                "task":"claim_route","wire":[67,4],"in":[["64.80|85|91|95","grant","tag","exe[B,sha]x2","before[B,sha]","[after,stdout]x2","711?"],"[[[ns20,rss5]x2]x2]"],
                "pick":[0,[679,707,712,717,727]],"ci":687,"job":[67],"dispatch":false,"retry":false}),
        Wire(64) if n.key == "claim_select" => json!({
                "task":"claim_select","in":[64,84,"rev64","actor","[id,bond][]"],"source":706,
                "out":[64,84,"header","selector","terms_sha","need259"],"next":705,"dispatch":false,"retry":false}),
        Wire(64) if n.key == "claim_verify" => json!({
                "task":["claim_verify",["draft704","approved_tag","grant603"]],"wire":[64,85],
                "out":[64,"header","cost","frame"],"host":707,"dispatch":false,"retry":false}),
        Wire(64) if n.key == "claim_plan" => json!({
                "task":"claim_plan","in":[64,82,"rev64","actor","[id,bond][]"],"source":695,
                "out":[64,82,[80,3,"rev64","tag"],"writes","reads","need603"],"next":694,
                "grant":false,"dispatch":false,"retry":false}),
        Wire(64) if n.key == "claim_prepare" => json!({
                "task":["claim_prepare",["draft693","approved_tag","grant603"]],
                "review":[64,83],"compile":[64,80],"out":677,"host":679,"dispatch":false,"retry":false}),
        Wire(64) if n.key == "claim_scope" => json!({
                "task":"claim_scope","in":[64,81,"rev",582,[2,"n","[actor,cursor?][]"],"grant|null"],
                "event":[8,"actor","unique_offer","4*reward"],"out":[64,"binding","counts",603,"missing|null"],"next":677,
                "grant":false,"dispatch":false,"retry":false}),
        Wire(64) if n.key == "claim_commit" => json!({
                "task":["claim_commit",["review676","rev","claims","reads","grant"]],"wire":[64,80],
                "out":[64,[80,3,"rev64","tag"],["n","bond","reads","write_B","total_B"],"frame"],
                "host":679,"max_B":65536,"dispatch":false,"retry":false}),
        Bridge(84, mode) => json!({"bridge":84,"mode":mode,"bin":"wtn-zyme-claim",
                "argv":[84,"dir","rev64","limits603"],"mask":3,"in":["actor","ids|start,step,[mod,]n"],
                "only":"unassigned_plain","out":704,"dispatch":false,"retry":false}),
        Bridge(88, mode) => json!({"bridge":88,"mode":mode,"bin":"wtn-zyme-claim",
                "argv":[88,"dir","rev64","approved_tag","grant603"],"mask":259,"in":"canonical_draft706",
                "out":["added","balance"],"fault21":"uncertain","dispatch":false,"retry":false}),
        Bridge(86, mode) => json!({"bridge":86,"mode":mode,"bin":"wtn-zyme-claim",
                "argv":[86,"dir","rev64","approved_tag","grant603"],"mask":259,"in":"frame705",
                "out":["added","balance"],"fault21":"uncertain","dispatch":false,"retry":false}),
        Bridge(82, mode) => json!({"bridge":82,"mode":mode,"bin":"wtn-zyme-claim","build":686,
                "argv":[82,"dir","rev64","limits603"],"mask":3,"in":["[actor,start,step,n]","[actor,ids]"],
                "only":"unassigned_plain","out":693,"dispatch":false,"retry":false}),
        Bridge(80, mode) => json!({"bridge":80,"mode":mode,"bin":"wtn-zyme-claim","build":686,
                "argv":[80,"dir","rev64","tag","grant603..."],"stdin":"frame",
                "only":"existing,unsigned,unassigned,no_proof","19":"stale","21":"reconcile","dispatch":false,"retry":false}),

        _ => return None,
    })
}
