use super::*;

impl Graph {
    pub(super) fn show(&self, agent: Scope, id: Id) -> Vec<Value> {
        let n = &self.nodes[&id];
        let mut result = vec![self.row(agent, id)];
        result.push(match n.kind {
            Check if n.key=="src/agent/context/page.rs"=>json!({"probe":["target/release/examples/evidence",52,"base","new"],
                "scope":"trusted_equal_graph","clock":"warm_stdio_ns","proof":562,"evidence":"59.json","dispatch":false}),
            Rule if n.key == "rss_floor" => {
                let job: Value = serde_json::from_str(include_str!(concat!(
                    env!("CARGO_MANIFEST_DIR"),
                    "/ci/7.json"
                ))).unwrap();
                json!({"link":[19,job],"in":["baseline_B","page_B","factor"],
                    "out":["budget_B","upper_x","page_fits"]})
            }
            Managed if !agent.managed => json!({"argv":[17],"q":n.key}),
            Rule if n.key=="row_parts"=>json!({
                "next":{"get":"ref","from":"row","at":"utf8_B"},"tokens":[112,4096],
                "part":"concat then JSON decode","end":"next.at absent","restart":0,
                "resume":["task","next","ref"],"live":"one row per ref","dispatch":false}),
            Call | Managed => json!({"q":n.key}),
            Op => {
                let op = (id - 200) as u8;
                let (input, out) = ports(op).unwrap();
                json!({"op":op,"in":input,"out":out,"bits":bits(op),"schema":[10]})
            }
            Event => json!({"q":"ledger","event":id-300}),
            Type => json!({"type":id-400}),
            Wire(55) if n.key=="ci_reference"=>json!({
                "task":"ci_reference","wire":[55,4],"in":[["cpu7",691],"[issued_s,now_s,sha256x4]|null"],
                "out":[55,4,"key","0=reuse|1=scope|2=probe|3=clock|4=ttl|5=hash","mask","runs",false],
                "ttl_s":3600,"retest":true,"dispatch":false}),
            Wire(55) if n.key=="ci_delta"=>json!({
                "wire":[55,3],"task":"ci_delta","in":["windows","policy|null"],
                "capture":["sh","ci/phase.sh","request","base_id","next_id"],
                "task_out":["seal","base_sha256","[match,lost,new,host,tag]","max_ms_B","counts_by_dir","pass|null"],
                "scope":"host+job+id+tag","policy":675,"page":671,"dispatch":false}),
            Wire(55) if n.key=="ci_sites"=>json!({
                "wire":[55,3],"task":"ci_sites","in":670,
                "row":["job","id","tag|pair","0=matched|3=lost|4=new|5=host|6=tag","ms?","B?"],
                "metric":["before","after","0=within3pct|1=up|2=down","null|0=pass|1=direction|2=limit"],
                "dispatch":false}),
            Contract if n.key=="ci_forecast"=>json!({
                "pin":["sh","ci/phase.sh","pin","base_id"],
                "check":["sh","ci/phase.sh","check","base_id","next_id"],
                "stdin":["pin",["[job,id,504=ms|505=B,0=within3pct|1=up|2=down,max_abs_delta]"]],
                "omitted":"within3pct","null":"observe_only","trust":"verified_artifacts","dispatch":false}),
            Wire(55) if n.key=="ci_place"=>json!({
                "wire":[55,2],"task":"ci_place","input":"two_windows","capture":["sh","ci/place.sh","record","run_id"],
                "groups":[[1095],[1216,1217,1218]],"lanes":[[0,1],[2,3]],"unit":"job_s",
                "out":[55,2,"owners","[observed,estimated]x2","worst_bps","seal",false],
                "max_bps":9700,"assume":"fixed_phase_times","dispatch":false}),
            Wire(30) => json!({"op":30,"main":[30,3],"main_branch":"main","native":[30,1],"checks":[30,2],"check_branch":"native/check","next":"eval_reply",
                "out":["op","dag","key","workflow"],"branch":"native/arm64"}),
            Contract if n.key=="purchase_selection"=>json!({"call":"checks","args":["choose"],"job":[62,7],"dispatch":false}),
            Contract if n.key=="purchase_lowering"=>json!({"call":"checks","args":["lower"],"wire":[62,8],"dispatch":false}),
            Contract if n.key=="delivery_cursor"=>json!({"out":[69,"token","verified_prefix","request|null"],"next":[69,"token","reply"],
                "stop":"null|fault","error":"drop","trust":"pinned_host_ordered_reply","channel":"initialized_read_only",
                "budget":"0|batch.items.B","dispatch":false,"retry":false,"consumed":false}),
            Contract if n.key=="claim_pipeline"=>json!({
                "extend":678,"scope_last":[[84,"exe","2x25x3"],[88,"2x25x2"]],"order":[[706,705,707],[706,712]],
                "ns":"sum","rss_B":"max","exe_B":"unique_sum","approval":"external","dispatch":false,"retry":false}),
            Contract if n.key=="claim_pair"=>json!({
                "evidence":"55.json#/claims","processes":[["add","snapshot"],[679,707]],"equal":["initial","ledger","stdout"],
                "ns":"sum","rss_B":"max","gate":[97,103,103,97],"windows":2,"next":678,"dispatch":false,"retry":false}),
            Contract if n.key=="quote_host"=>json!({
                "build":["sh","bridge/quote.sh","wtn_git","target"],"bin":"release/wtn-zyme-quote",
                "argv":["fixed_market","quote","name|-"],"stdin":"names_lf","limits":[256,100,1048576],
                "requires":"immutable_local_authorized_cli_inputs","cache":"success_per_process","series":666,
                "exit":[0,1,2],"dispatch":false,"retry":false}),
            Contract if n.key=="input_plan"=>json!({
                "out":[66,2,["ready","stop?",false,false],"states","probe_row[]","seal"],
                "states":["paid","match","mismatch","pending","check"],
                "reply":["seal","[probe_row,bool|null][]"],"host":"deals.input_evidence","run":"one state, prefix+decimal i from 0, grants hex bit i lsb0",
                "dispatch":false,"retry":false}),
            Contract if n.key=="selected_order"=>json!({
                "out":[65,2,["stop0|requote1|review2","flags",false,false],"old_indices","[cost,stake]x[old,new]","seal?"],
                "flags":[545,[32,"pending"],[64,"bound"],[128,"no_gain"],[256,"echo"]],
                "dispatch":false,"retry":false,"record":["sh","ci/record.sh","run_id","supply"]}),
            Contract if n.key=="supply_decision"=>json!({
                "out":[65,["covered0|review1|stop2","index?",false],["committed","reachable","blocked","missing"],
                    ["i,faults,cost,stake,redundant[]"],["rev","seal"]],
                "faults":[[1,"stale"],[2,"seller"],[4,"limit"],[8,"blocked"],[16,"redundant"]],
                "rank":["cost","stake","i"],"consumed":false,"dispatch":false,"retry":false,"evidence":"55.json",
                "record":["sh","ci/record.sh","run_id","supply"]}),
            Contract if n.key=="view_route"=>json!({
                "record":["sh","ci/record.sh","run_id","view"],"local":[62,10,"7.json","8.json"],
                "head":[533,"eligible_or_0","winner","stable","met"],"costs":565,"append":572,
                "gate":[5,4,">3%","no_regression","WTN+split"],"dispatch":false,"retry":false}),
            Contract if n.key=="view_costs"=>json!({
                "edge":["work|split","metric",["base","new","wins","stable","met"]],
                "plans":[6,"perf/protocol.json#/commit_view/plan"],"peaks":567,"bin":575,
                "mask":[[1,"ns",1],[4,"rss_B",2]],"scope":"matched.witness","dispatch":false}),
            Contract if n.key=="view_peaks"=>json!({"in":[62,10,"7.json","8.json",1],
                "out":[567,"strict_or_0","mode","split","rows"],
                "row":["metric","wtn","split","mode","mask_wtn","mask_split"],
                "peak":["i0","max"],"mask":"pair>103%","base":538,"dispatch":false,"retry":false}),
            Contract if n.key=="view_binary"=>json!({"in":[62,10,"7.json","8.json",3],
                "bin":"wtn-zyme-view","argv":535,"work":[35,36],"scores":"12.json#/11",
                "spec":"perf/protocol.json#/view_bin","dispatch":false,"retry":false}),
            Contract if n.key=="write_costs"=>json!({"in":[62,10,"7.json","8.json",4],
                "out":[579,"plans","B","ns","rss","mask","reuse","fit","uses"],
                "record":["sh","ci/record.sh","id","view"],"scope":"header.65536",
                "spec":"perf/protocol.json#/series","dispatch":false,"retry":false}),
            Contract if n.key=="append_route"=>json!({"in":[62,10,"7.json","8.json",2],
                "head":[572,"strict_or_0","winner","median_mask","met"],"peaks":[6,567],
                "work":[33,34],"source":"8.json#/append","scores":"12.json#/10",
                "proof":573,"dispatch":false,"retry":false}),
            Contract if n.key=="read_overlap"=>json!({
                "in":[64,1,[[9],[9,0],[9],[9],[9,0],[9]]],
                "equal":["drop(p)","take(n-p)"],"proof":"CommitView.checked_view",
                "evidence":"proof/ledger/scope.json#/kernel/commit_view/overlap",
                "next":563,"dispatch":false}),
            Contract if n.key=="program_route"=>json!({
                "in":[62,10,"7.json","8.json",6],"prior":"prior.78","scores":"12.json#/13","work":[37,38,39],
                "control":[40,575],"row":["work","0|78","B","grades","masks"],"dispatch":false,"retry":false}),
            Contract if n.key=="probe_route"=>json!({
                "in":[62,12,"observed.probe.raw"],"out":[632,"rows"],
                "row":["scope","627|0","grades","masks"],
                "record":["sh","ci/record.sh","run_id","reuse"],
                "spec":"perf/probe.json","dispatch":false,"retry":false}),
            Contract if n.key=="reuse_route"=>json!({
                "in":[62,11,"observed.index.outsiders.series.raw"],
                "out":[624,"616|0","wire_B","grades","masks"],"spec":"perf/reuse.json",
                "record":["sh","ci/record.sh","run_id","reuse"],"dispatch":false,"retry":false}),
            Contract|Consumer=>json!({"call":"impact","args":[id]}),
            Rule if n.key=="ordered_reuse"=>json!({"call":"impact","args":[id]}),
            Rule if n.key=="fit_reuse"=>json!({
                "task":["run","fit_reuse",[["who","source","latest|rev"],"ids[1..8]",["unit","min","limit","event_B"],"pages"]],
                "pages":[["match_paid.args","structuredContent"]],"start":[],"next":611,
                "spec":614,"grant":false,"dispatch":false,"retry":false}),
            Check if n.key=="examples/evidence/reuse.rs"=>json!({
                "pick":["mask_lsb0","margin","event_B"],"order":["max:1","min:2","min:0"],
                "pages":[16,64],"rounds":1,"proof":613,"evidence":"63.json",
                "record":["sh","ci/record.sh","run_id","reuse"]}),
            Rule if n.key=="check_reuse"=>json!({
                "task":["run","check_reuse",["scope","ids","terms","pages","reuse_exact.structuredContent-ticket"]],
                "from":610,"required":["if_revision","source","actor","totals","ids"],
                "match":"review_only","grant":false,"dispatch":false,"retry":false}),
            Rule if n.key=="reuse_probe"=>json!({
                "task":"reuse","5":["scope","ids","terms"],"6":["link",["next.arguments","body-ticket"]],
                "args":610,"stop":["end","covered"],"hold":16,"route":632,"proof":629,
                "session":true,"grant":false,"retry":false,"dispatch":false}),
            Rule if n.key=="reuse_index"=>json!({
                "task":"reuse","0":["scope","ids","pages"],"1":["link","page"],
                "2":["link","terms"],"3":["link","terms","preview-ticket"],"4":617,
                "args":610,"route":624,"proof":619,"session":true,"grant":false,"retry":false,"dispatch":false}),
            Rule if n.key=="reuse_grid"=>json!({
                "task":["reuse",4,"link","terms[]|product"],
                "product":["product","unit[]","min[]","limit[]","B[]"],
                "row":["mask","margin","B","empty0|low1|ok2"],"max":4096,
                "record":620,"dispatch":false}),
            Check if n.key=="examples/evidence/reuse/index.rs"=>json!({
                "task":616,"record":["sh","ci/record.sh","run_id","reuse"],"path":"observed/index",
                "stats":["n","p50_ns","p95_ns"],"scope":["compile","fit+WTN","review","series"],"grant":false}),
            Rule if n.key=="source_graph"=>json!({
                "build":["cargo","build","--locked","--target-dir","target","--manifest-path","source/Cargo.toml"],
                "bin":"target/debug/wtn-zyme-source","argv":[0,".","../wtn"],
                "in":["api"],
                "ci":"62.json","limit":400}),
            Rule if n.key=="json_writer"=>crate::author::schema(),
            Rule if n.key=="local_trial"=>json!({"wire":[63,["trial"]],"tool":"zyme_trial","entry":{"op":"trial"},
                "bundle":["sh","ci/trial-bundle.sh"],"target":"aarch64-apple-darwin","scope":"session",
                "network":false,"publish":false,"dispatch":false,"verify":["sh","ci/trial.sh","binary"]}),
            Rule if n.key=="trial_install"=>match crate::agent::context::tasks::install() {
                Ok(entry)=>json!({"target":529,"source":"src/agent/context/tasks/catalog.json#/install",
                    "build_rev":entry["argv"][5],"tool":"zyme_trial","check":[63,["run","verify_install",["$install"]]],
                    "origin":586,"dispatch":false,"publish":false}),
                Err(_)=>json!({"fault":31,"dispatch":false,"publish":false}),
            },
            Rule if n.key=="trial_origin"=>match crate::agent::context::tasks::install_proof(){
                Ok(p)=>json!({"target":566,"scope":"source","frames":584,"sessions":p["sessions"],
                    "verify":["sh","ci/trial-pin.sh",p["source"][1],p["source"][0]],
                    "receipt":"ci/trial-pin.json","dispatch":false,"publish":false}),
                Err(_)=>json!({"fault":31,"dispatch":false,"publish":false}),
            },
            Rule if n.key=="trial_arguments"=>json!({"target":529,"dispatch":false,
                "arguments":["sh","ci/trial-grid.sh","binary"],"integer":"unsigned_decimal_digits","evidence":"58.json",
                "record":["sh","ci/record.sh","run_id","trial"]}),
            Rule if n.key=="trial_frames"=>json!({"target":529,"live":589,"lf_B":crate::Agent::TRIAL_FRAME_BYTES,
                "modes":["execute","reject_id","close"],"error":-32600,"notify":false,"retry":false,
                "dispatch":false,"evidence":"58.json#/frames","record":["sh","ci/record.sh","run_id","trial"]}),
            Rule if n.key=="trial_live"=>json!({"from":["tools/list","zyme_trial","_meta",Agent::TRIAL_FRAME_KEY],
                "task":["run","trial_live",["value|null","wire_B_inc_lf"]],"scope":"same_session",
                "unknown":"hold","dispatch":false,"retry":false}),
            Rule if n.key=="approved_pair"=>json!({"wire":[62,9,"metric","observed?"],"example":[63,["run","approved",[520]]],"head":["version","metric","route","chosen","targets","peak_resolved","fragile"],"dispatch":false,"scope":"temporary"}),
            Rule if n.key=="recover_reward"=>json!({
                "task":["run","recover_reward",["same_market","transfer.match|[]","claim|claims.latest"]],
                "terms":[null,"unknown",0,"match",1,"claim",2,"phase",4,"payer",8,"by",16,"amount"],
                "scope":"transfer","attribution":null,"retry":false,"dispatch":false}),
            Rule if n.key=="recover_intake"=>json!({
                "task":["run","recover_intake",["same_shelf_inputs","unique_row_file","rows+summary"]],
                "env":{"WTN_INTAKE":"1"},"read":["wtn-trial","check","FILE.."],"exit":1,
                "limit":64,"indices":0,"retry":false,"dispatch":false,"observations":593}),
            Rule if n.key=="intake_observations"=>json!({
                "scope":"local_wtn_distinct","order":["check","accept"],"sizes":[1,4,32],
                "view":[20,"view","proof/ledger/scope.json","/kernel/intake/observations/rows/5/ns_rss_B"],
                "cells":["before","after"],"peer":"wtn/reorder_start","dispatch":false}),
            Rule if n.key=="resume_read"=>json!({"tool":"task","seal":["needs","checkpoint"],"next":["needs","resume"],"host":false,"out":["inspect","retain"],"asserts":["read_plan"],"excludes":["payment","durability","consumption"]}),
            Wire(62)=>json!({"op":62,"schema":[62],"tool":{"q":"checks"},"queue":{"q":"queue"}}),
            Wire(63)=>json!({"op":63,"schema":[63,["schema"]],"tool":{"q":"task"},"graph":["edges","links","recent"]}),
            Metric=>crate::checks::schema()["metrics"].as_array().unwrap().iter().find(|r|r[0]==id).unwrap().clone(),
            Wire(59) => json!({"op":59,"example":[59,["pattern"]],"exact":true,"source":"src/agent/context/calls/claims.json","write":false}),
            Wire(60) => json!({"op":60,"example":[60],"input":[["revision","binary","cpu","run","job"],"reports"],"dispatch":false}),
            Wire(61)=>json!({"op":61,"in":[["dag"],["source","args"],["ref"]],"out":[61,"request",["flat_B","selected_B"],"source_pin","reply_sha256"],"dispatch":false}),
            Wire(58) => json!({"op":58,"example":[58,crate::target::Pattern::example()],"out":[58,"n","bytes","pin"],"read":[58,"pin","dag",[0,"event"]],"bytes":[1,"at","n"],"node":[2,"id"],"exact":[3,"source_pin"],"select":61,"dispatch":false}),
            Wire(45) => json!({"op":45,"next":46,"program":[2,"nodes"],"names":["A-Z","a-z","0-9","-","."],"limits":[100,500],"legacy":1,"dispatch":false}),
            Wire(37) => json!({"op":37,"example":[37,[10,0,10,1,35,54],[[3,3],[0,1]],[],[40,35],100],
                "in":["src","seed","constants","ops","limit"],
                "out":["op","pass","history","bundle|fault","wasm_sha256?"],
                "host":"z3","persist":false}),
            Wire(38) => json!({"op":38,"variant":7,"in":["event[4][]"],"out":["receipt[11][]"],
                "example":[38,7,[[2,1,0,50],[7,1,3,10],[0,3,0,0]]],
                "keys":"u16_stride","fallback":"exact","persist":false,
                "sparse":{"key":[10,6],"mask":64,"inline":7,"tail":2,"width":[16,32,64]}}),
            Wire(42) => {
                let spec: Value=serde_json::from_str(include_str!(concat!(
                    env!("CARGO_MANIFEST_DIR"),"/streams/1.json"
                ))).unwrap();
                json!({"op":42,"example":[42,spec,[[2,1,0,50],[7,1,3,10],[0,3,0,0]],0],
                    "objectives":["ns*B","ns","B"],"B":"workspace_estimate",
                    "out":["op","key","package","id","evidence","result?"],
                    "replay":[40,"key","package","id","rows"],"execute":43,"persist":false})
            }
            Wire(_) if n.key == "packed_ledger" => json!({"schema":[51,crate::book::tape::ID]}),
            Wire(57) => json!({"op":57,"in":["events[2..7]","[actor,from?][]"],
                "kernel":[57,"job","inputs","queries"],
                "out":["free","earned","next?","[claim,free,earned][]"],
                "page":crate::book::held::PAGE,"order":"decimal_lex","from":"inclusive"}),
            Wire(70) => json!({"op":70,"scope":"role,modern,n,width,repeat|[]",
                "try":{"call":"task","args":["run","delivery_lookup",[["--buyer",true,256,7,false]]]},
                "out":"70,run,scope,route,calls,p50_p95_ns,host?","stream":554,"trust":"match_host"}),
            Wire(69) => json!({"op":69,"stream":[0,1],"in":[["exe_sha256","role","modern","profile_pin","budget"],"profile|null=index","[id,sha256,bytes][]"],
                "profile":553,"lookup":556,"out":555,"max":256,"modern":"2026-07-28","legacy":"2025-11-25","dispatch":false,"retry":false}),
            Wire(68) => json!({"op":68,"task":"delivery_profile","profile":[["exe_sha256","role","modern","n","width","repeat"],"sample.551","holdout.551"],
                "out":[68,"pin","route","masks",false],"record":["sh","ci/record.sh","run_id","delivery"],"path":"profiles","lookup":556,"stream":554,"dispatch":false}),
            Wire(67) if n.key=="claim_route"=>json!({
                "task":"claim_route","wire":[67,4],"in":[["64.80|85","grant","tag","exe[B,sha]x2","before[B,sha]","[after,stdout]x2","711?"],"[[[ns20,rss5]x2]x2]"],
                "pick":[0,[679,707,712]],"ci":687,"job":[67],"dispatch":false,"retry":false}),
            Wire(67) if n.key=="quote_route"=>json!({
                "wire":[67,3],"task":"quote_route","job":[67],
                "in":[["req650|666","seal","[B,sha256]x2_exe","[B,sha256]x2_out","receipt_if666"],"[[[ns20,rss5]x2]x2]"],
                "metrics":["p50","p95","max_rss","exe_B"],"percent":[97,103,103,97],
                "out":[67,3,"pick","flags","id","metrics",false],"dispatch":false,"retry":false}),
            Wire(67) if n.key=="input_route"=>json!({
                "wire":[67,2],"task":"input_route","job":[67],"in":[["wtn64","scope64","output64","count"],"[sample,holdout]"],
                "pair":"[direct,review] each [p50_ns,p95_ns,wtn_peak_B,total_wire_B]",
                "out":[67,2,"index","flags","seal",false],"dispatch":false,"retry":false}),
            Wire(67) => json!({"op":67,"task":"delivery_route","job":[67],"in":["count","[p50_ns,p95_ns,max_rss_B,wire_B][4]"],
                "rows":["base.serial","new.serial","base.pipeline","new.batch"],"percent":[97,103,103,97],
                "out":[67,"preferred","failed_mask|8_single",false],"record":["sh","ci/record.sh","run_id","delivery"],"dispatch":false}),
            Wire(66) if n.key=="input_review"=>json!({
                "wire":[66,2],"task":"input_review","in":["scope64","[order,paid_offset?,required,paid_proof?,may_read][]","reply?"],
                "scope":"trusted revision+actor+grants","required":"registered check-* or sha256-*","max":256,
                "run":["n","prefix","offset","required","proof?","grants"],
                "out":644,"dispatch":false,"retry":false}),
            Wire(66) => json!({"op":66,"task":"delivery_check","in":["[id,sha256?][]","current.reads.structuredContent"],
                "route":551,"host":"trusted_ordered_reply","out":[66,["matched_all","next_index?",false],"states","seal"],
                "states":["match","unchecked","mismatch","withheld","error","encoded"],
                "consumed":false,"dispatch":false,"retry":false,"evidence":"56.json"}),
            Wire(65) if n.key=="quote_series"=>json!({
                "wire":[65,4],"task":"quote_series","in":[["needs64","deals64"],["prefix","base32","step16","span1..65536","n1..256"]],
                "name":"prefix+dec(base+i*step%span)","host":652,"argv":["root","65","0=pair|-=read|1=trace"],
                "stdin":"wire+in LF <=512B","task_out":["seal",["n","unique","share"],["lfB","wireB"]],
                "next":667,"dispatch":false,"retry":false}),
            Wire(65) if n.key=="quote_trace"=>json!({
                "wire":[65,5],"task":"quote_trace","in":["req666",[65,1,"seal","n","hex2lsb","packet"],["WTN_B","sha256"]],
                "trust":"authorized_fixed_pair_host","task_out":["seal",["fresh","rebound","exact","error"]],
                "page":668,"next":651,"dispatch":false,"retry":false}),
            Wire(65) if n.key=="quote_path"=>json!({
                "wire":[65,5],"task":"quote_path","in":667,"row":["0=fresh|1=rebound|2=exact|3=error","source_index0"],
                "dispatch":false,"retry":false}),
            Wire(65) if n.key=="quote_order"=>json!({
                "wire":[65,3],"task":"quote_order","in":["snapshot64","names[]"],"slice":["spread",4],
                "plan":650,"dispatch":false,"retry":false}),
            Wire(65) if n.key=="quote_slots"=>json!({
                "wire":[65,3],"task":"quote_slots","in":["snapshot64","names[]"],"name":"[a-zA-Z0-9.-]{1,100}","except":"-",
                "count":[1,256],"out":[65,3,"seal","first","slots","uses",false,"shape"],
                "task_out":["seal",["n","unique"]],"page":"quote_order",
                "host":652,"next":651,"dispatch":false,"retry":false}),
            Wire(65) if n.key=="selected_supply"=>json!({
                "wire":[65,2],"task":"selected_supply","schema":541,"host":"current_payer_need_plain_paid_only",
                "bound_input_output_or_unknown":{"scope":[0,0],"stop":64},
                "in":["rev64","terms","active","[fungible_items,unbound_rows]","[rev,quote|null,lines]","null|[seal,[rev,fresh,lines]]"],
                "out":638,"dispatch":false,"retry":false}),
            Wire(65) => json!({"op":65,"job":[65],"task":"supply_review","host":"verified_current_payer_need",
                "in":["rev64","have,want,cap,balance,reserve,max_cost,max_stake,sellers","[id,paid01,cost,takes,gives][]","[rev64,quote64,[id,seller,cost,stake,takes,gives][]][]"],
                "masks":"u64","rows":64,"quotes":16,"out":545,"dispatch":false,"retry":false}),
            Wire(64) if n.key=="claim_select"=>json!({
                "task":"claim_select","in":[64,84,"rev64","actor","[id,bond][]"],"source":706,
                "out":[64,84,"header","selector","terms_sha","need259"],"next":705,"dispatch":false,"retry":false}),
            Wire(64) if n.key=="claim_verify"=>json!({
                "task":["claim_verify",["draft704","approved_tag","grant603"]],"wire":[64,85],
                "out":[64,"header","cost","frame"],"host":707,"dispatch":false,"retry":false}),
            Wire(64) if n.key=="claim_plan"=>json!({
                "task":"claim_plan","in":[64,82,"rev64","actor","[id,bond][]"],"source":695,
                "out":[64,82,[80,3,"rev64","tag"],"writes","reads","need603"],"next":694,
                "grant":false,"dispatch":false,"retry":false}),
            Wire(64) if n.key=="claim_prepare"=>json!({
                "task":["claim_prepare",["draft693","approved_tag","grant603"]],
                "review":[64,83],"compile":[64,80],"out":677,"host":679,"dispatch":false,"retry":false}),
            Wire(64) if n.key=="claim_scope"=>json!({
                "task":"claim_scope","in":[64,81,"rev",582,[2,"n","[actor,cursor?][]"],"grant|null"],
                "event":[8,"actor","unique_offer","4*reward"],"out":[64,"binding","counts",603,"missing|null"],"next":677,
                "grant":false,"dispatch":false,"retry":false}),
            Wire(64) if n.key=="claim_commit"=>json!({
                "task":["claim_commit",["review676","rev","claims","reads","grant"]],"wire":[64,80],
                "out":[64,[80,3,"rev64","tag"],["n","bond","reads","write_B","total_B"],"frame"],
                "host":679,"max_B":65536,"dispatch":false,"retry":false}),
            Wire(64) if n.key=="program_scope"=>json!({
                "task":["run","program_scope",["rev","writes","reads","grant|null"]],
                "wire":[64,79],"out":[64,"binding78","counts","need","missing|null"],
                "words":603,"grant":false,"next":601,
                "dispatch":false,"retry":false}),
            Rule if n.key=="program_limits"=>json!({
                "words":["op_mask","actor.lo","actor.hi","claim.lo","claim.hi","recipient.lo","recipient.hi","debit","max","writes"],
                "missing":"1<<word","unused":"[0,0] ignored","read":"actor","grant":false,"dispatch":false,"retry":false}),
            Rule if n.key=="checked_program"=>json!({
                "task":["run","checked_program",["review","rev","writes","reads","grant"]],
                "review":{"2":["600.ref",0]},"missing":0,
                "out":[595,"same","covered","binding","counts"],"grant":false,"dispatch":false,"retry":false}),
            Wire(64) if n.key=="program_commit"=>json!({
                "in":[64,78,"rev",582,[2,"total","pattern"]],"task":["plan_commit",78],
                "out":[64,"binding","counts","frame"],"max_B":65536,"host":596,
                "cost":594,"preview":600,"dispatch":false,"retry":false}),
            Wire(64) if n.key=="plan_reads"=>json!({
                "plan":["plan_reads",[64,"kind","rows"],["op",["total","period","literal_B","selected_B"],"queries"]],
                "queries":["[actor,cursor?][]",["1=stdin|2=header","total<=65536","period[1..total]"]],
                "check":568,"next":533,"dispatch":false}),
            Wire(64) if n.key=="plan_writes"=>json!({"in":[64,3,"events"],"task":"plan_writes",
                "out":[64,["count","prefix","period","plain_B","selected_B"],"events|program"],
                "program":582,"word":590,"next":[578,533,65],
                "cost":579,"dispatch":false}),
            Rule if n.key=="write_word"=>json!({
                "in":"jsonl:[64,3,[","bits":["amount:30","kind:2","who:16","arg_or_op:16"],
                "scope":"fit","proof":"CommitView.words_exact","fallback":"value","cost":579,"dispatch":false}),
            Rule if n.key=="write_program"=>json!({
                "in":[3,"n<=65536","prefix[0..16]","[op,x,y,z][1..64]"],
                "j":"i-prefix.len","p":"cycle.len","lane":"j%p","field":"u64|[b,d,m?]",
                "value":"(b+d*(j/p))%m","no_mod":"b+d*(j/p)","dispatch":false}),
            Rule if n.key=="plan_commit"=>json!({
                "task":["run","plan_commit",["mode","revision","events","queries"]],
                "out":["header","write_cost","read_cost","writes","reads"],
                "reuse":583,"preview":[79,600],"proof":536,"dispatch":false,"retry":false}),
            Rule if n.key=="reuse_commit"=>json!({
                "task":["scoped","commit_view",["mode","revision",{"2":["id",3]},{"2":["id",4]}],[[2,["id",3]],[3,["id",4]]]],
                "id":"plan_commit.ref","out":564,"dispatch":false,"retry":false}),
            Wire(64) => json!({"op":64,"modes":[74,76],"in":["mode","rev_hex","job?","rows","queries"],
                "plan":563,"task":["commit_view","compile_commit_view"],"out":564,"dispatch":false,
                "retry":false,"evidence":["8.json#/commit_view","12.json",[31,32]],"route":538}),
            Rule if n.key=="commit_binding"=>json!({
                "out":["op",["mode",3,"rev_hex","seal"],["writes","debit","reads","split","bytes"],"stdin|null"],
                "schema":"bridge/protocol.json#/matched/view","retry":false,"dispatch":false,
                "seal":"expanded_stdin","header":2}),
            Wire(op) => json!({"op":op}),
            Certified => json!({"argv":[14,15],"op":id}),
            Bridge(69, _) => {
                json!({"bridge":69,"modes":[0,1,3],"schema":[51,crate::book::tape::ID]})
            }
            Bridge(84,mode)=>json!({"bridge":84,"mode":mode,"bin":"wtn-zyme-claim",
                "argv":[84,"dir","rev64","limits603"],"mask":3,"in":["actor","ids|start,step,[mod,]n"],
                "only":"unassigned_plain","out":704,"dispatch":false,"retry":false}),
            Bridge(88,mode)=>json!({"bridge":88,"mode":mode,"bin":"wtn-zyme-claim",
                "argv":[88,"dir","rev64","approved_tag","grant603"],"mask":259,"in":"canonical_draft706",
                "out":["added","balance"],"fault21":"uncertain","dispatch":false,"retry":false}),
            Bridge(86,mode)=>json!({"bridge":86,"mode":mode,"bin":"wtn-zyme-claim",
                "argv":[86,"dir","rev64","approved_tag","grant603"],"mask":259,"in":"frame705",
                "out":["added","balance"],"fault21":"uncertain","dispatch":false,"retry":false}),
            Bridge(82,mode)=>json!({"bridge":82,"mode":mode,"bin":"wtn-zyme-claim","build":686,
                "argv":[82,"dir","rev64","limits603"],"mask":3,"in":["[actor,start,step,n]","[actor,ids]"],
                "only":"unassigned_plain","out":693,"dispatch":false,"retry":false}),
            Bridge(80,mode)=>json!({"bridge":80,"mode":mode,"bin":"wtn-zyme-claim","build":686,
                "argv":[80,"dir","rev64","tag","grant603..."],"stdin":"frame",
                "only":"existing,unsigned,unassigned,no_proof","19":"stale","21":"reconcile","dispatch":false,"retry":false}),
            Bridge(78,mode)=>json!({"bridge":78,"mode":mode,"bin":"wtn-zyme-program",
                "argv":[78,"dir","rev_hex","seal","scope3..."],"stdin":"frame","fault21":"reconcile",
                "schema":"bridge/protocol.json#/matched/program","preview":600,"retry":false,"dispatch":false}),
            Bridge(host @ (74|76),mode)=>json!({"bridge":host,"mode":mode,"op":64,"schema":"bridge/protocol.json#/matched",
                "argv":[host,"dir","rev_hex","seal","scope3..."],"fault21":"reconcile","retry":false}),
            Bridge(host @ 70..=73, mode) => {
                json!({"bridge":host,"mode":mode,"schema":"bridge/protocol.json#/matched",
                    "argv":if mode == 3 {json!([host,"dir","rev_hex","scope3..."])} else {json!([host,"dir"])}})
            }
            Bridge(host, mode) => json!({"bridge":host,"mode":mode}),
            Goal if matches!(id, 31..=33) => {
                json!({"baseline_over_candidate_min":if id==33{100}else{1000},"gate":"12.json"})
            }
            _ => json!({"call":"find","args":[3,id]}),
        });
        result
    }
}
