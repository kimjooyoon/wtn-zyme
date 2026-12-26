use super::*;

const MODES: [&str; 8] = [
    "search",
    "show",
    "edges",
    "why",
    "list",
    "path",
    "direction",
    "relations",
];

fn menu() -> Vec<Value> {
    vec![
        json!({"call":"find","args":["append"]}),
        json!([0, "search", "term"]),
        json!([1, "show", "id|key"]),
        json!([2, "edges", "id", "-?rel|*", "1..4"]),
        json!([3, "why", "id"]),
        json!([4, "list", "kind|*", "state|*?"]),
        json!([5, "path", "src", "dst"]),
        json!([6, "direction"]),
        json!([7, "relations"]),
        json!([8, "guard", "key", "state", "src", "rel", "dst"]),
    ]
}

impl Graph {
    fn search(&self, term: &str) -> R<Vec<Id>> {
        if term.len() > 96 || !term.is_ascii() || term.as_bytes().iter().any(u8::is_ascii_control) {
            return Err((27, 1));
        }
        let term = term.trim_ascii();
        if let Some(&id) = self.names.get(term) {
            return Ok(vec![id]);
        }
        let mut lower = [0u8; 96];
        let term = if term.as_bytes().iter().any(u8::is_ascii_uppercase) {
            let bytes = &mut lower[..term.len()];
            bytes.copy_from_slice(term.as_bytes());
            bytes.make_ascii_lowercase();
            let word = std::str::from_utf8(bytes).unwrap();
            if let Some(&id) = self.names.get(word) {
                return Ok(vec![id]);
            }
            word
        } else {
            term
        };
        let mut words = [""; 8];
        let mut count = 0;
        for s in term.split([' ', '_', '-']).filter(|s| !s.is_empty()) {
            *words.get_mut(count).ok_or((27, 1))? = s;
            count += 1;
        }
        if count == 0 {
            return Err((27, 1));
        }
        let parts = &words[..count];
        let mut hits = vec![];
        for (&id, n) in &self.nodes {
            if n.kind == Check {
                continue;
            }
            let score = if n.tags.split_ascii_whitespace().any(|tag| tag == term) {
                0
            } else if n.key.starts_with(term) {
                1
            } else if parts
                .iter()
                .all(|s| n.key.contains(s) || n.tags.contains(s))
            {
                2
            } else {
                continue;
            };
            hits.push((score, id));
        }
        hits.sort_unstable();
        Ok(hits.into_iter().map(|(_, id)| id).collect())
    }

    fn resolve(&self, term: &Value) -> R<Vec<Id>> {
        if let Some(s) = term.as_str() {
            return self.search(s);
        }
        let id = term
            .as_u64()
            .and_then(|v| Id::try_from(v).ok())
            .ok_or((27, 1))?;
        Ok(self
            .nodes
            .contains_key(&id)
            .then_some(id)
            .into_iter()
            .collect())
    }

    fn row(&self, agent: Scope, id: Id) -> Value {
        let n = &self.nodes[&id];
        json!([id, n.key, n.state(agent), n.kind.key()])
    }

    fn results(&self, agent: Scope, ids: &[Id]) -> Vec<Value> {
        if ids.is_empty() {
            return vec![json!([0, "unknown"])];
        }
        ids.iter().map(|&id| self.row(agent, id)).collect()
    }

    fn show(&self, agent: Scope, id: Id) -> Vec<Value> {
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
            Call | Managed => json!({"q":n.key}),
            Op => {
                let op = (id - 200) as u8;
                let (input, out) = ports(op).unwrap();
                json!({"op":op,"in":input,"out":out,"bits":bits(op),"schema":[10]})
            }
            Event => json!({"q":"ledger","event":id-300}),
            Type => json!({"type":id-400}),
            Wire(30) => json!({"op":30,"main":[30,3],"main_branch":"main","native":[30,1],"checks":[30,2],"check_branch":"native/check","next":"eval_reply",
                "out":["op","dag","key","workflow"],"branch":"native/arm64"}),
            Contract if n.key=="purchase_selection"=>json!({"call":"checks","args":["choose"],"job":[62,7],"dispatch":false}),
            Contract if n.key=="purchase_lowering"=>json!({"call":"checks","args":["lower"],"wire":[62,8],"dispatch":false}),
            Contract if n.key=="delivery_cursor"=>json!({"out":[69,"token","verified_prefix","request|null"],"next":[69,"token","reply"],
                "stop":"null|fault","error":"drop","trust":"pinned_host_ordered_reply","channel":"initialized_read_only",
                "budget":"0|batch.items.B","dispatch":false,"retry":false,"consumed":false}),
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
            Contract|Consumer=>json!({"call":"impact","args":[id]}),
            Rule if n.key=="ordered_reuse"=>json!({"call":"impact","args":[id]}),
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
            Wire(67) => json!({"op":67,"task":"delivery_route","job":[67],"in":["count","[p50_ns,p95_ns,max_rss_B,wire_B][4]"],
                "rows":["base.serial","new.serial","base.pipeline","new.batch"],"percent":[97,103,103,97],
                "out":[67,"preferred","failed_mask|8_single",false],"record":["sh","ci/record.sh","run_id","delivery"],"dispatch":false}),
            Wire(66) => json!({"op":66,"task":"delivery_check","in":["[id,sha256?][]","current.reads.structuredContent"],
                "route":551,"host":"trusted_ordered_reply","out":[66,["matched_all","next_index?",false],"states","seal"],
                "states":["match","unchecked","mismatch","withheld","error","encoded"],
                "consumed":false,"dispatch":false,"retry":false,"evidence":"56.json"}),
            Wire(65) => json!({"op":65,"job":[65],"task":"supply_review","host":"verified_current_payer_need",
                "in":["rev64","have,want,cap,balance,reserve,max_cost,max_stake,sellers","[id,paid01,cost,takes,gives][]","[rev64,quote64,[id,seller,cost,stake,takes,gives][]][]"],
                "masks":"u64","rows":64,"quotes":16,"out":545,"dispatch":false,"retry":false}),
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

    fn guard(&self, agent: Scope, mut clauses: &[Value]) -> R<Vec<Value>> {
        let flat = clauses.first().is_some_and(Value::is_string);
        if !(1..=48).contains(&clauses.len()) || (flat && !clauses.iter().all(Value::is_string)) {
            return Err((27, 0));
        }
        let exact = |v: &Value| match v {
            Value::String(s) => self.names.get(s.as_str()).copied(),
            _ => v
                .as_u64()
                .and_then(|n| Id::try_from(n).ok())
                .filter(|i| self.nodes.contains_key(i)),
        };
        let mut failure = None;
        let mut count = 0;
        while !clauses.is_empty() {
            let i = count;
            if i == 16 {
                return Err((27, i));
            }
            count += 1;
            let parts = if flat {
                let pred = clauses.get(1).and_then(Value::as_str).ok_or((27, i))?;
                let width = if state_key(pred) { 2 } else { 3 };
                clauses.split_off(..width).ok_or((27, i))?
            } else {
                clauses
                    .split_off_first()
                    .and_then(Value::as_array)
                    .ok_or((27, i))?
                    .as_slice()
            };
            if !matches!(parts.len(), 2 | 3)
                || parts
                    .iter()
                    .any(|v| !v.is_u64() && v.as_str().is_none_or(|s| s.is_empty() || s.len() > 96))
            {
                return Err((27, i));
            }
            let pred = parts[1].as_str().ok_or((27, i))?;
            if parts.len() == 2 && !state_key(pred)
                || parts.len() == 3 && !Relation::ALL.iter().any(|r| r.key() == pred)
            {
                return Err((27, i));
            }
            if failure.is_some() {
                continue;
            }
            let Some(id) = exact(&parts[0]) else {
                failure = Some(vec![json!([0, i, "unknown", 0])]);
                continue;
            };
            let n = &self.nodes[&id];
            let pass = if let Some(target) = parts.get(2) {
                let Some(to) = exact(target) else {
                    failure = Some(vec![json!([0, i, "unknown", 2])]);
                    continue;
                };
                n.out.iter().any(|&(rel, t)| rel.key() == pred && t == to)
            } else {
                n.state(agent) == pred
            };
            if !pass {
                failure = Some(vec![
                    json!([0, i, "mismatch"]),
                    self.row(agent, id),
                    json!({"call":"find","args":[3,id]}),
                ]);
            }
        }
        Ok(failure.unwrap_or_else(|| vec![json!([1, count])]))
    }

    fn edge(&self, id: Id, rel: Relation, to: Id) -> Value {
        json!([id, rel.key(), to, self.nodes[&to].key])
    }

    fn why(&self, agent: Scope, id: Id) -> Vec<Value> {
        let mut result = vec![self.row(agent, id)];
        let n = &self.nodes[&id];
        let mut checks = BTreeSet::new();
        for &(r, t) in &n.out {
            if matches!(
                r,
                Because
                    | Alternative
                    | Requires
                    | Uses
                    | Prioritizes
                    | Targets
                    | Prefers
                    | Fallback
                    | MeasuredBy
                    | ConsumedBy
                    | ComparedAt
                    | CheckedBy
            ) {
                result.push(self.edge(id, r, t));
                if r == CheckedBy {
                    checks.insert(t);
                }
            }
        }
        for &(r, t) in &n.out {
            if matches!(r, Because | Requires) {
                for &(e, k) in &self.nodes[&t].out {
                    if e == CheckedBy && checks.insert(k) {
                        result.push(self.edge(t, e, k))
                    }
                }
            }
        }
        if result.len() == 1 {
            for &(rel, from) in &n.back {
                if matches!(rel, Uses | Requires | Alternative | Offers | CheckedBy) && from != 1 {
                    result.push(json!([
                        id,
                        format!("-{}", rel.key()),
                        from,
                        self.nodes[&from].key
                    ]))
                }
            }
        }
        if result.len() == 1 {
            result.push(json!([id, "reason_unknown"]))
        }
        result
    }

    fn edges(&self, start: Id, filter: &str, depth: u64) -> R<Vec<Value>> {
        let (reverse, key) = match filter.strip_prefix('-') {
            Some(k) => (true, k),
            None => (false, filter),
        };
        if !(1..=4).contains(&depth)
            || (key != "*" && !Relation::ALL.iter().any(|r| r.key() == key))
        {
            return Err((27, 2));
        }
        let mut seen = BTreeSet::from([start]);
        let mut todo = VecDeque::from([(start, 0)]);
        let mut out = vec![];
        while let Some((id, d)) = todo.pop_front() {
            let n = &self.nodes[&id];
            for &(rel, to) in if reverse { &n.back } else { &n.out } {
                if key != "*" && key != rel.key() {
                    continue;
                }
                if reverse {
                    out.push(json!([
                        id,
                        format!("-{}", rel.key()),
                        to,
                        self.nodes[&to].key
                    ]))
                } else {
                    out.push(self.edge(id, rel, to))
                }
                if d + 1 < depth && seen.insert(to) {
                    todo.push_back((to, d + 1))
                }
            }
        }
        Ok(out)
    }

    fn path(&self, agent: Scope, src: Id, dst: Id) -> Vec<Value> {
        let mut back = BTreeMap::new();
        let mut todo = VecDeque::from([src]);
        while let Some(id) = todo.pop_front() {
            if id == dst {
                let mut next = dst;
                let mut path = vec![];
                while next != src {
                    let (from, rel) = back[&next];
                    path.push(self.edge(from, rel, next));
                    next = from;
                }
                path.push(self.row(agent, src));
                path.reverse();
                return path;
            }
            for &(rel, to) in &self.nodes[&id].out {
                if to != src
                    && let std::collections::btree_map::Entry::Vacant(v) = back.entry(to)
                {
                    v.insert((id, rel));
                    todo.push_back(to)
                }
            }
        }
        vec![json!([0, "unreachable", src, dst])]
    }
}

fn state_key(state: &str) -> bool {
    matches!(
        state,
        "available"
            | "needs_program"
            | "needs_examples"
            | "needs_17"
            | "needs_14_or_15"
            | "needs_bridge"
            | "goal"
            | "external"
            | "excluded"
            | "defined"
    )
}

pub(in super::super) fn fallback(term: &str) -> R<Vec<Value>> {
    let graph = Graph::get()?;
    let ids = match graph.search(term) {
        Ok(ids) => ids,
        Err((27, _)) => return Ok(vec![]),
        Err(err) => return Err(err),
    };
    Ok(ids
        .into_iter()
        .map(|id| json!({"call":"find","args":[1,graph.nodes[&id].key]}))
        .collect())
}

pub(in super::super) fn shorthand(agent: Scope, q: &str) -> R<Vec<Value>> {
    if q.is_empty() {
        return ask(agent, &[]);
    }
    if let Some(s) = q.strip_prefix('?') {
        return ask(agent, &[json!(3), json!(s)]);
    }
    ask(agent, &[json!(0), json!(q)])
}

pub(in super::super) fn ask(agent: Scope, args: &[Value]) -> R<Vec<Value>> {
    let g = Graph::get()?;
    let Some((mode, tail)) = args.split_first() else {
        return Ok(menu());
    };
    if mode == 8 || mode == "guard" {
        return g.guard(agent, tail);
    }
    if args.len() > 4
        || args
            .iter()
            .any(|v| !v.is_u64() && v.as_str().is_none_or(|s| s.len() > 96))
    {
        return Err((27, 0));
    }
    if let [Value::String(s)] = args {
        if let Some(term) = s.strip_prefix('?') {
            return shorthand(agent, term);
        }
        if !matches!(s.as_str(), "direction" | "relations") {
            return Ok(g.results(agent, &g.search(s)?));
        }
    }
    let code = mode
        .as_u64()
        .or_else(|| MODES.iter().position(|&s| s == mode).map(|i| i as u64))
        .ok_or((27, 0))?;
    fn string(v: &Value) -> R<&str> {
        v.as_str().ok_or((27, 1))
    }
    match (code, tail) {
        (6, []) => Ok(g.why(agent, g.id("zyme")?)),
        (7, []) => Ok(Relation::ALL.iter().map(|r| json!(r.key())).collect()),
        (4, [kind, rest @ ..]) if rest.len() <= 1 => {
            let kind = string(kind)?;
            let state = rest.first().map(string).transpose()?.unwrap_or("*");
            if kind != "*" && !g.nodes.values().any(|n| n.kind.key() == kind) {
                return Err((27, 1));
            }
            if state != "*" && !state_key(state) {
                return Err((27, 2));
            }
            Ok(g.nodes
                .iter()
                .filter(|(_, n)| {
                    (kind == "*" || kind == n.kind.key())
                        && (state == "*" || state == n.state(agent))
                })
                .map(|(&id, _)| g.row(agent, id))
                .collect())
        }
        (0 | 1 | 3, [_]) | (2, [_] | [_, _] | [_, _, _]) | (5, [_, _]) => {
            let hits = g.resolve(&tail[0])?;
            let [id] = *hits.as_slice() else {
                return Ok(g.results(agent, &hits));
            };
            Ok(match code {
                0 => g.results(agent, &hits),
                1 => g.show(agent, id),
                2 => g.edges(
                    id,
                    tail.get(1).map(string).transpose()?.unwrap_or("*"),
                    match tail.get(2) {
                        None => 1,
                        Some(Value::String(s)) if s.len() == 1 => s.parse().map_err(|_| (27, 3))?,
                        Some(v) => v.as_u64().ok_or((27, 3))?,
                    },
                )?,
                3 => g.why(agent, id),
                5 => {
                    let dest = g.resolve(&tail[1])?;
                    let [to] = *dest.as_slice() else {
                        return Ok(g.results(agent, &dest));
                    };
                    g.path(agent, id, to)
                }
                _ => unreachable!(),
            })
        }
        _ => Err((27, 0)),
    }
}
