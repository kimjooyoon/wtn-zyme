use crate::{BTreeSet, Graph, LIMIT, Result, Value, git, hash, json};
use std::io::{BufRead, Read};
pub fn line(input: &mut impl BufRead) -> Result<Option<Vec<u8>>> {
    let mut buf = Vec::new();
    if input.take(4097).read_until(b'\n', &mut buf)? == 0 {
        return Ok(None);
    }
    if buf.len() > 4096 {
        return Err("frame".into());
    }
    Ok(Some(buf))
}
impl Graph {
    pub fn impact(&self, changes: &BTreeSet<String>) -> BTreeSet<crate::Edge> {
        let mut hits = BTreeSet::new();
        let mut seen = changes.clone();
        let mut wave = changes.clone();
        while !wave.is_empty() {
            let mut next = BTreeSet::new();
            for (a, r, b) in &self.data.edges {
                if !wave.contains(b) {
                    continue;
                }
                hits.insert((a.clone(), r.clone(), b.clone()));
                if seen.insert(a.clone()) {
                    next.insert(a.clone());
                }
            }
            wave = next;
        }
        for (a, r, b) in &self.data.edges {
            if seen.contains(a) && matches!(r.as_str(), "test" | "checked_by" | "src" | "sha256") {
                hits.insert((a.clone(), r.clone(), b.clone()));
            }
        }
        hits
    }

    fn rows(&self, op: &str, key: &str) -> Option<Vec<Value>> {
        let data = &self.data;
        let mut rows = vec![];
        match op {
            "api" if key.is_empty() => rows.extend([
                json!(["lookup", "id|token|field", "current+target+historical"]),
                json!(["api", "name|terms|*", "no_dispatch"]),
                json!(["page", ["stamp", "n", "next", "rows"], "128..4096B"]),
            ]),
            "api" => {
                static ENTRIES: std::sync::OnceLock<Vec<(Value, String)>> =
                    std::sync::OnceLock::new();
                let entries=ENTRIES.get_or_init(||{
                  let mut entries=vec![
                json!(["jsonl",["op", "key|null", "128..4096 B?", "next?"],["query", "n", "next", "rows"]]),
                json!(["lookup","id|token|field","current+target+historical"]),
                json!(["preview","exact_id|task|[id,args]|[id,null,field]","field=inputs|result|seal","pure_no_dispatch"]),
                json!(["work","workers=1..32|[workers,lane,ticket]|id|checks|pins|versions|advance","single_owner_per_family","one_check_per_file"]),
                json!(["work","advance","CI GitHub Actions native verify merge","read_only"]),
                json!(["work","ledger","paired WTN add snapshot latency peak RSS thresholds read-only"]),
                json!(["work","columns|[columns,id]|resident|[resident,id]|heap|[heap,id]","cold 71 vs selected 106 or 110, warm min 71+106 vs min 71+106+109"]),
                json!(["work","scale","WTN add snapshot adaptive paired 18432 24576 cargo peak RSS phases no dispatch"]),
                json!(["work","event_commit","commit_events 114 typed statements full WTN lifecycle atomic approval retained phase cost"]),
                json!(["work","phase_commit","commit_phases 113 vs 72 + 112 vs WTN add snapshot retained atomic ledger revision"]),
                json!(["work","phase","phase_scan 112 phase_counts phases phase_runs claim range paired WTN snapshot peak RSS"]),
                json!(["work","scatter","compiled irregular snapshot 103 ordered balance revision paired WTN 73 75"]),
                json!(["work","fused","add snapshot WTN 76 104 precondition retained commit text binary no retry"]),
                json!(["work","gather","snapshot cursor reuse WTN 73 75 shared reference active canceled read-only"]),
                json!(["work","lookup|[lookup,id]|[lookup,find,prefix]|[lookup,affected,paths]","pinned WTN MCP symbols and formal file candidates no skip"]),
                json!(["work","restart|[restart,id]","WTN add snapshot receipts reopens synthetic cut points feedback flow restore no retry"]),
                json!(["work","trials","paired task admission","id hold pairs spread_bp worth"]),
                json!(["work","screen|[screen,id]","fixed calls bytes errors before timing, no promotion"]),
                json!(["work","gaps|[gaps,family]","pending ranked evidence gaps missing implementations comparisons holds consume verified CI only"]),
                json!(["work",["spread","id"],"paired elapsed_ns peak_bytes extrema original sample index raw paths"]),
                json!(["work",["affected","repo/path..."],"parallel dedup suggested checks","no_skip"]),
                json!(["work",["mask","repo/path..."],"parallel affected checks 64 bit hex","sorted unique path index 0=lsb"]),
                json!(["work",["resume","refill_cursor","[lane,group][]"],"parallel acknowledged groups only","no_global_lease"]),
                json!(["work",["refill","epoch","workers=1..32","finished_groups[]","[lane,group][]"],"parallel resume idle workers","advisory"]),
                json!(["work","costs","parallel epoch and pending rank order","batch items"]),
                json!(["work",["pack","workers=1..32","epoch","cost_ns[] in pending order"],"parallel lanes","estimate_only"]),
                json!(["work",["speed",["epoch","before","after"],"..."],["work_sha256","out_sha256","ns","checks"],"parallel paired wall including queue","unverified"]),
                json!(["work",["frontier","workers=1..32"],"parallel concurrency bound","unit_cost_only"]),
                json!(["work",["scope","[workers,lane,ticket]","optional_changed_paths[]"],"parallel fixture and test ownership","outside_hold","advisory"]),
                json!(["work",["handoff","state",["worker","group"],"optional_changed_paths[]"],
                    "state=refill|resume receipt","parallel active scope","relative_paths",
                    [{"lane":"worker","group":"group","paths":"count","advisory":true,"dispatch":false,"exclusive":false},["path","id","lines"]],
                    ["within",["worker","group"],"count","advisory","no_skip"],["hold","outside_scope","bad"]]),
                json!(["native",[13,60,"graph","plan","run","attempt","graph_sha256","observations?"],"verify gated graph stages","host_only"]),
                json!(["native",[13,61,"directory"],"checkpoint model proof and task map","host_only"]),
                json!(["native",[13,62,"[graph,head]?"],"pinned source refs","host_only"]),
                json!(["native",[13,63,"gate"],"decision proof","host_only"]),
                json!(["native",[13,64],"restart proof","host_only"]),
                json!(["native",[13,65,"run|emit","directory"],"synthetic fixture parity","host_only"]),
                json!(["native",[13,62,"wtn"],"pinned WTN source","host_only"]),
                json!(["native",[13,66,"file","append?"],"original parity","host_only"]),
                json!(["native",[13,67,"1?|2 graph run attempt receipt"],"WTN ZYME delivery evidence and batch costs","temporary_only","no_promotion"]),
                json!(["native",[13,73,"1|step?"],"design or single pair all or 31 paired prepared step","no_promotion"]),
                json!(["native",[13,74],"WTN MCP retained grants original page seal","synthetic_sessions"]),
                json!(["native",[13,78],"formal.find checks staged WTN file combinations","host_only"]),
                json!(["native",[13,77],"paired payout positions WTN MCP read usage purchase replay_checks","no_promotion"]),
                json!(["native",[13,76],"requested heap peak retained release","no_promotion"]),
                json!(["native",[13,75,"1|step?"],"resident indexed preview pairs","no_promotion"]),
                json!(["native",[13,68,"graph","run","attempt","build_dir? local only if absent"],"WTN ZYME ZYME_BRIDGE ZYME_METER ZYME_HEAP release matched ledger pairs","temporary_only"]),
                json!(["native",[13,69,"graph","run","attempt","receipt","previous_samples?"],"replay paired ledger observations","no_dispatch"]),
                json!(["native",[13,"71|22","matrix=0|gate=1|proof=2"],"batch stream","host_only"]),
                json!(["native",[13,18,"pairs=1..31"],"queue enrollment paired timing identical pending snapshot","temporary_only"]),
                json!(["native",[13,"53=trial|57=trial_grid|54=preview|58=join"],"MCP synthetic verified protocol sessions","host_only"]),
                json!(["feature|why|worth","target_id"]),
                json!(["next","outcome|goal|family|target?","design_only"]),
                json!(["forecast",["target_id","before","after"],["calls","input_bytes","elapsed_ns","peak_bytes","decision_errors"],"or fixed [calls,input_bytes,decision_errors] before timing","no_promotion"]),
                json!(["checkpoint","null=active|10..100",["id","state","outcome"]]),
                json!(["batch","null=summary|groups|items|missing|checks|schedule|evidence|costs|fold|cycle|period|retained|coverage|bundle|stream","unique_unverified","10%=report"]),
                json!(["schedule",["if_accepted","remaining","minimum","size","through","mode"]]),
                json!(["terms","prefix|[field,prefix]"]),
                json!(["milestones|criteria|samples"]),
                json!(["argv",["HEAD", "index", "ci", "report", "partition"],"repo..."]),
                json!([
                    "where",
                    "symbol|repo#feature",
                    ["repo/path", "first", "last"]
                ]),
                json!(["slice", ["repo/path", "first", "last"], 400]),
                json!(["route", ["from", "to"]]),
                json!(["links|impact", "repo/path|repo#feature"]),
                json!([
                    "cases",
                    ["repo/path", "line?"],
                    ["manifest#row", "relation", "span"]
                ]),
                json!(["copies", "repo/path?", "review"]),
                json!(["repos|hold|open|changed|large|file"]),
                json!([
                    "counts",
                    ["current", "planned", "remaining", "total", "historical"]
                ]),
                json!(["features", "repo#id prefix?", ["id", "kind", "stage?"]]),
                json!(["plan",["stage","first_family","in_progress","targets","done","planned"]]),
                json!(["goals",["planned","in_progress","done"]]),
                json!(["choose",["goal|family",{"goal":"resume","known":["wtn#reconcile"]}],"development_only"]),
                json!(["roadmap","goal|stage|id_prefix|io|state",["id","state","stage","goal"]]),
                json!(["spec|example","family_id"]),
                json!(["probe","family_id|[family_id,sample]","synthetic_only"]),
                json!(["metric","key"]),
                json!(["outcomes","goal?",["id","goal","deliverable","state_counts"]]),
                json!(["outcome","id"]),
                json!(["find",{"term":["receipt","scope"],"reference":"wtn#reconcile"},"exact_intersection",
                    ["term","goal","family","outcome","input","output","metric","reference","needs","decision","gain","lower","state?","ready?","checkpoint=active|10..100"]]),
                json!(["mcp",[17,"62.json","sha256"],"zyme_graph"]),
                json!(["stage", "10..100", ["metric", "op", "limit", "unit"]]),
                json!([
                    "emit",
                    [7, "62.json", "sha256"],
                    "diff",
                    [9, "old", "sha256", "new", "sha256"]
                ]),
                json!(["worktree", "graph=>common owner", "duplicate=>hold"]),
                json!(["index", [6], "stdout", [20, "emit", "ci/order.json"]]),
                json!([
                    "replay",
                    [5, "62.json", "sha256"],
                    ["sh", "ci/record.sh", "run", "sources"],
                    "no_slice"
                ]),
                json!(["partition","stdin",["path","sha256",["name","first","last"]],"stdout","no_write"]),
                  ];
                  for op in crate::tool::OPS {
                    if !entries.iter().any(|r|r[0].as_str().is_some_and(|key|key.split('|').any(|k|k==*op))){
                        entries.push(json!([op]));
                    }
                  }
                  entries.into_iter().map(|v|{let index=v.to_string().to_ascii_lowercase();(v,index)}).collect()
                });
                if !key.is_ascii() || key.len() > 96 || key.bytes().any(|b| b.is_ascii_control()) {
                    return None;
                }
                let pattern = key.to_ascii_lowercase();
                let parts: Vec<_> = pattern.split_ascii_whitespace().collect();
                if parts.is_empty() || parts.len() > 8 {
                    return None;
                }
                for (value, index) in entries {
                    if key == "*" || parts.iter().all(|p| index.contains(p)) {
                        rows.push(value.clone());
                    }
                }
            }
            "repos" => {
                for (name, rev) in &self.repos {
                    rows.push(json!([name, rev]));
                }
            }
            "hold" => {
                for issue in &data.faults {
                    rows.push(json!(issue));
                }
            }
            "open" => {
                for issue in &data.unresolved {
                    rows.push(json!(issue));
                }
            }
            "changed" => {
                for key in &self.changed {
                    rows.push(json!([
                        key,
                        self.baseline.get(key),
                        self.files.get(key).map(|f| f.lines)
                    ]));
                }
            }
            "file" => {
                let f = self.files.get(key)?;
                let repo = key.split_once('/')?.0;
                rows.push(json!([
                    key,
                    self.repos[repo],
                    f.id,
                    f.lines,
                    f.bytes,
                    git::code(key)
                ]));
            }
            "large" => {
                for (p, f) in &self.files {
                    if f.lines > LIMIT
                        && git::code(p)
                        && (key.is_empty() || p.split_once('/')?.0 == key)
                    {
                        rows.push(json!([p, f.lines, f.bytes]));
                    }
                }
                rows.sort_by_key(|v| std::cmp::Reverse(v[1].as_u64()));
            }
            "where" => {
                for hit in data.defs.get(key)? {
                    rows.push(json!(hit));
                }
            }
            "links" | "impact" => {
                if !data.nodes.contains(key)
                    && !self.files.contains_key(key)
                    && !self.changed.contains(key)
                {
                    return None;
                }
                if op == "links" {
                    for edge in &data.edges {
                        if edge.0 == key || edge.2 == key {
                            rows.push(json!(edge));
                        }
                    }
                } else {
                    for edge in self.impact(&BTreeSet::from([key.to_string()])) {
                        rows.push(json!(edge));
                    }
                }
            }
            "copies" => {
                for (pin, hits) in &data.dupes {
                    if key.is_empty() || hits.iter().any(|hit| hit.0 == key) {
                        for hit in hits {
                            rows.push(json!([pin, hit]));
                        }
                    }
                }
            }
            _ => return None,
        }
        Some(rows)
    }

    fn route(&self, key: &Value) -> Option<Vec<Value>> {
        use std::collections::{BTreeMap, VecDeque};
        let [from, to] = key.as_array()?.as_slice() else {
            return None;
        };
        let (from, to) = (from.as_str()?, to.as_str()?);
        let mut queue = VecDeque::from([from]);
        let mut seen = BTreeSet::from([from]);
        let mut parents = BTreeMap::new();
        while let Some(node) = queue.pop_front() {
            if node == to {
                if !self.data.files.contains(node) && !self.data.nodes.contains(node) {
                    return None;
                }
                let mut path = vec![];
                let mut current = node;
                while current != from {
                    let edge: &crate::Edge = parents.get(current).copied()?;
                    path.push(json!(edge));
                    current = &edge.0;
                }
                path.reverse();
                return Some(path);
            }
            for edge in self
                .data
                .edges
                .range((node.to_string(), String::new(), String::new())..)
                .take_while(|e| e.0 == node)
            {
                if seen.insert(&edge.2) {
                    parents.insert(edge.2.as_str(), edge);
                    queue.push_back(&edge.2);
                }
            }
        }
        None
    }

    fn slice(&self, key: &Value) -> Option<Vec<Value>> {
        let [file, lo, hi] = key.as_array()?.as_slice() else {
            return None;
        };
        let (file, lo, hi) = (file.as_str()?, lo.as_u64()? as usize, hi.as_u64()? as usize);
        let f = self.files.get(file)?;
        if f.text.is_empty()
            || !git::code(file)
            || lo == 0
            || hi < lo
            || hi > f.lines
            || hi - lo >= LIMIT
        {
            return None;
        }
        Some(
            f.text
                .lines()
                .enumerate()
                .take(hi)
                .skip(lo - 1)
                .map(|(i, line)| json!([i + 1, line]))
                .collect(),
        )
    }

    pub fn ask(&self, v: &Value) -> Option<Value> {
        let fields = v.as_array()?;
        let op = fields.first()?.as_str()?;
        let empty = json!("");
        let key = fields.get(1).filter(|k| !k.is_null()).unwrap_or(&empty);
        if fields.len() > 4 {
            return None;
        }
        let cap = fields.get(2).map_or(Some(768), Value::as_u64)? as usize;
        if !(128..=4096).contains(&cap) {
            return None;
        }
        let domain = if op == "api" { "api/4" } else { op };
        let mut stamp = hash(format!("{}\0{domain}\0{key}", self.epoch).as_bytes());
        stamp.truncate(32);
        let start = if let Some(cursor) = fields.get(3) {
            if cursor.as_array()?.len() != 2 || cursor[0] != stamp {
                return None;
            }
            usize::try_from(cursor[1].as_u64()?).ok()?
        } else {
            0
        };
        let rows = match op {
            "features" | "counts" | "plan" | "stage" => self.inventory.query(op, key)?,
            "roadmap" | "goals" | "choose" | "why" | "metric" | "spec" | "feature" | "probe"
            | "example" | "milestones" | "criteria" | "samples" | "worth" | "lookup"
            | "forecast" => self.roadmap(op, key)?,
            "batch" => self.batch_rows(key)?,
            "preview" => self.preview(key)?,
            "work" => self.work_rows(key)?,
            "outcomes" | "outcome" | "next" | "checkpoint" => self.outcomes(op, key)?,
            "find" | "terms" => self.find_plan(op, key)?,
            "cases" => self.cases(key)?,
            "route" => self.route(key)?,
            "slice" => self.slice(key)?,
            _ => self.rows(op, key.as_str()?)?,
        };
        if start > rows.len() {
            return None;
        }
        let mut page = vec![];
        let mut last = json!([stamp, rows.len(), null, []]);
        for (i, row) in rows.iter().enumerate().skip(start) {
            page.push(row);
            let next = if i + 1 == rows.len() {
                Value::Null
            } else {
                json!([stamp, i + 1])
            };
            let trial = json!([stamp, rows.len(), next, page]);
            let n = serde_json::to_vec(&trial).ok()?.len() + 1;
            if n > cap {
                if i == start {
                    return Some(json!([-1, 4, n]));
                }
                break;
            }
            last = trial;
        }
        Some(last)
    }
}
