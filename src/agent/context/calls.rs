use super::{Agent, Context, Program, R, Value, array, json};
use crate::{agent::Catalog, library::Bank, session::numbers};

mod capabilities;
pub(super) mod impact;
mod policy;

const JOBS: [&str; 9] = [
    "split_fee",
    "priced_offers",
    "name",
    "price_step",
    "spend",
    "status",
    "opportunities",
    "route",
    "terms",
];
const OPS: [&str; 15] = [
    "add",
    "sub",
    "mul",
    "ge",
    "min",
    "max",
    "div",
    "rem",
    "eq",
    "and",
    "or",
    "shortfall",
    "distance",
    "mask",
    "xor",
];
const FLOW: [&str; 24] = [
    "find",
    "price",
    "quote",
    "ledger",
    "compile",
    "operators",
    "learn",
    "run",
    "check",
    "improve",
    "graph",
    "prove",
    "examples",
    "events",
    "image",
    "restore",
    "focus",
    "compare",
    "cost",
    "pattern",
    "impact",
    "repack",
    "checks",
    "task",
];
const HOST: [&str; 5] = ["issues", "claim_issue", "release_issue", "daemon", "queue"];
const EVENTS: [&str; 8] = [
    "balance", "claim", "deposit", "grant", "withdraw", "offer", "cancel", "pay",
];

use super::Retained;
use crate::daemon::Kind;

type Output = R<(Vec<Value>, Retained)>;
fn rows(v: Vec<Value>) -> Output {
    Ok((v, Retained::Data))
}

fn quote_fields() -> R<Value> {
    static FIELDS: std::sync::OnceLock<R<Value>> = std::sync::OnceLock::new();
    FIELDS
        .get_or_init(|| {
            let schema: Value =
                serde_json::from_str(include_str!("../../../ecosystem/protocol.json"))
                    .map_err(|_| (27, 68))?;
            let parts = array(&schema["rx"][4], 68)?
                .iter()
                .find(|p| p[0] == 68)
                .ok_or((27, 68))?;
            let mut columns = vec![];
            for id in &array(parts, 68)?[1..] {
                let k = id.as_u64().ok_or((27, 68))? as usize;
                columns.extend_from_slice(array(&schema["numeric"][k][3], k)?);
            }
            for name in &mut columns {
                if name == "spend.free" {
                    *name = json!("free")
                } else if name == "spend.earned" {
                    *name = json!("earned")
                }
            }
            Ok(Value::Array(columns))
        })
        .clone()
}

fn example(program: &Program) -> R<Option<Value>> {
    if let Some(row) = program.examples.first() {
        return Ok(Some(row.clone()));
    }
    let n = program.plan.arity();
    for v in [1, 2, 0] {
        let args = vec![v; n];
        match program.plan.eval_with(&args, &[]) {
            Ok(result) => return Ok(Some(json!([args, result[0][1]]))),
            Err((7, _)) if n == 0 => break,
            Err((7, _)) => continue,
            Err(e) => return Err(e),
        }
    }
    Ok(None)
}

fn needs_program(name: &str) -> bool {
    matches!(
        name,
        "run"
            | "check"
            | "improve"
            | "graph"
            | "prove"
            | "examples"
            | "image"
            | "focus"
            | "compare"
    )
}

fn describe(name: &str, active: Option<(u32, &Program)>) -> R<Value> {
    let mut call = json!({"call":name});
    if name == "task" {
        return Ok(
            json!({"example":{"call":"task","args":["catalog"]},"run":["run","name|ref|plan","args[]"],"read":["schema","needs","show","recent","edges","links","trial","next","feedback"],"wire":63,"host":false}),
        );
    }
    if name == "repack" {
        return Ok(
            json!({"example":{"call":"repack","args":[[[0,[2,[[1,1],[1,0],[5,1,[0,1]]]],[[97],17]],[2,0,128]]]},"or":["source","args"],"out":["op","flat_B","packet_B"],"wire":[61,"ref"],"read":["byte","take<=512"],"dispatch":false}),
        );
    }
    if name == "impact" {
        return Ok(
            json!({"example":{"call":"impact","args":["pattern"]},"next":["contract","scale?","metric?"],"paths":["next","source","ordered_reuse"],"exact":true,"wire":59,"project":60}),
        );
    }
    if name == "pattern" {
        return Ok(
            json!({"example":{"call":"pattern","args":crate::target::Pattern::example()},"nodes":[[0,"v2","args"],[1,"a","b"],[2,"a","times"],[3,"a","first","n"]],"out":["events","bytes","pin"],"read":{"call":"pattern","ref":"id","args":[0,999999]},"dispatch":false}),
        );
    }
    if name == "queue" {
        return Ok(
            json!({"example":{"call":"queue","args":["next"]},"in":crate::checks::schema()["queue"],"put":["priority","class","revision","ordered_input_pins","targets"],"host":[18,"pin"],"serial":[19,"priority","tool","argv..."],"dispatch":false}),
        );
    }
    if name == "checks" {
        return Ok(
            json!({"example":{"call":"checks","args":["choose",520]},"schema":[62],"select":["metrics","gate","delta","plan","classes","feedback","observed","relative","serial","choose","selector","lower"]}),
        );
    }
    if name == "find" {
        return Ok(
            json!({"example":{"call":"find","args":["append"]},"grammar":{"q":"?"},"why":{"q":"??comments"}}),
        );
    }
    if let Some(id) = JOBS.iter().position(|n| *n == name) {
        let schema = &Catalog::get()?.index[1][id][5];
        let mut inputs = array(&schema[2], id)?.to_vec();
        if id == 4 {
            inputs.push(json!("has"))
        }
        let mut args = vec![1u64; inputs.len()];
        if id == 2 {
            args = vec![65, 1, 32]
        }
        call["args"] = json!(args);
        return Ok(json!({"example":call,"in":inputs,"out":schema[3],"bits":schema[4]}));
    }
    let (input, mut args, out) = match name {
        "price" => (
            json!(["amount", "proof:bit"]),
            json!([[17, 0], [19, 1]]),
            json!(["cost", "stake"]),
        ),
        "quote" => (
            json!(["earned", "has", "[amount,proof:bit][]"]),
            json!([22, 50, [[17, 0], [19, 1]]]),
            quote_fields()?,
        ),
        "ledger" => (
            json!(["event", "account", "target", "amount"]),
            json!([[3, 1, 0, 20], [0, 1, 0, 0]]),
            json!([
                "ok",
                "free",
                "earned",
                "phase",
                "reward_free",
                "reward_earned",
                "to_free",
                "to_earned",
                "fees_free",
                "fees_earned",
                "withdrawn"
            ]),
        ),
        "events" => (json!([]), json!([]), json!("ledger events")),
        "compile" => (
            json!([
                "[arg,slot]|[const,u64]|[operator,parent,parent]",
                "roots=last"
            ]),
            json!([["arg", 0], ["const", 2], ["mul", 0, 1]]),
            json!("program"),
        ),
        "operators" => (
            json!([]),
            json!([]),
            json!(["operator", "inputs", "output"]),
        ),
        "learn" => (
            json!(["inputs", "expected"]),
            json!([[[2], 4], [[3], 9], [[4], 16]]),
            json!("program"),
        ),
        "run" => (json!("rows|{get,col?}"), json!([[7], [8]]), json!("rows")),
        "check" | "improve" => (
            json!(["inputs", "expected"]),
            json!([[[7], 49]]),
            json!(if name == "check" {
                "first_mismatch"
            } else {
                "program"
            }),
        ),
        "issues" => (
            json!(["title?|#n?", "page?=1"]),
            json!([]),
            json!("[n,untrusted_title][] open unassigned local_free"),
        ),
        "claim_issue" | "release_issue" => {
            return Ok(
                json!({"call":name,"args":["n:u32"],"in":"local_session","out":"[n,held:bit]","next":{"q":"issues"}}),
            );
        }
        "daemon" => (
            json!([]),
            json!([]),
            json!([
                "ttl_s,plans,proofs,units,hits,cold,prepared,reused,expired,evicted",
                "issue|null"
            ]),
        ),
        "cost" => (
            json!(["[id,ms,rss_B][]", "previous[]"]),
            json!([[[1, 10, 20], [2, 5, 40]], [[1, 8, 19]]]),
            json!(["max_ids:ms,rss,+ms,+rss", "id,ms,rss,+ms/+rss/-ms/-rss"]),
        ),
        "compare" => (
            json!(["other_ref"]),
            json!([]),
            json!(["equal", "method", "counterexample?"]),
        ),
        "prove" => (json!([]), json!([]), json!("dag=wasm:QF_BV")),
        "image" => (json!([]), json!([]), json!("binary:hex32[]")),
        "restore" => {
            return Ok(
                json!({"call":"restore","in":"hex32[]|{get}","requires":"image","next":{"q":"image"}}),
            );
        }
        "focus" => (
            json!(["node?=root", "depth?=1:0..4"]),
            json!([]),
            json!(["id", "op", "type", "value|parents"]),
        ),
        "graph" => (json!([]), json!([]), json!("typed_nodes")),
        "examples" => (json!([]), json!([]), json!("training_rows")),
        _ => return Err((28, 0)),
    };
    if needs_program(name) {
        let Some((reference, program)) = active else {
            return Ok(json!({"call":name,"requires":"program","next":{"q":"learn"}}));
        };
        if name == "improve" {
            return Ok(json!({"call":name,"requires":"counterexample","next":{"q":"check"}}));
        }
        if name == "compare" {
            args = json!([reference]);
        }
        if matches!(name, "run" | "check") {
            let Some(row) = example(program)? else {
                let ty = if program.plan.graph.roots[0][0] == 9 {
                    "bool"
                } else {
                    "u64"
                };
                return Ok(
                    json!({"call":name,"requires":"inputs","output":ty,"next":{"call":"focus","ref":reference}}),
                );
            };
            let basis = if program.examples.is_empty() {
                "self"
            } else {
                "example"
            };
            let argument = if name == "check" { row } else { row[0].clone() };
            return Ok(
                json!({"basis":basis,"example":{"call":name,"ref":reference,"args":[argument]},"in":input,"out":out}),
            );
        }
        call["ref"] = json!(reference)
    }
    if args != json!([]) {
        call["args"] = args
    }
    let mut result = json!({"example":call,"in":input,"out":out});
    if name == "ledger" {
        result["packed"] = json!([51, crate::book::tape::ID]);
        result["select"] = json!([1, [3, 1, 0, 20]]);
    }
    Ok(result)
}

fn operators() -> Vec<Value> {
    OPS.iter()
        .enumerate()
        .map(|(i, name)| {
            let (input, out) = crate::link::ports(32 + i as u8).unwrap();
            let ty = |t| if t == 4 { "bit" } else { "u64" };
            json!([name, input.into_iter().map(ty).collect::<Vec<_>>(), ty(out)])
        })
        .collect()
}

fn compile(bank: &Bank, nodes: &[Value]) -> R<crate::Plan> {
    if !(1..=128).contains(&nodes.len()) {
        return Err((4, nodes.len()));
    }
    let mut body = Vec::with_capacity(nodes.len() + 1);
    let mut ty = 1;
    for (i, node) in nodes.iter().enumerate() {
        let parts = array(node, i)?;
        let name = parts.first().and_then(Value::as_str).ok_or((27, i))?;
        let op = match name {
            "arg" => 10,
            "const" => 1,
            _ => 32 + OPS.iter().position(|s| *s == name).ok_or((0, i))? as u8,
        };
        ty = crate::link::ports(op).ok_or((0, i))?.1;
        let mut row = parts.to_vec();
        row[0] = op.into();
        body.push(Value::Array(row));
    }
    body.push(json!([if ty == 4 { 54 } else { 48 }, nodes.len() - 1]));
    let p = bank.product(&json!([1, 0, [], body]))?;
    Ok(p.plan)
}

fn learn(agent: &Agent, examples: Vec<Value>) -> R<Program> {
    let bank = &agent.bank;
    let inferred = crate::synthesis::infer(
        bank,
        &json!(examples),
        &json!([0, 1, 2]),
        &json!((32..=46).collect::<Vec<_>>()),
        &json!(8192),
    )?;
    let def = &inferred[2];
    let mut local = bank.clone();
    let key = local.insert(def.clone())?;
    let n = array(&def[1], 1)?.len();
    let mut body: Vec<Value> = (0..n).map(|i| json!([10, i])).collect();
    let call: Vec<usize> = [12, 0].into_iter().chain(0..n).collect();
    body.push(json!(call));
    body.push(json!([if def[2] == 4 { 54 } else { 48 }, n]));
    let p = local.product(&json!([1, 0, [key], body]))?;
    let plan = agent
        .session
        .daemon
        .build(Kind::Inferred, &p.src, || Ok(p.plan))?;
    Ok(Program { plan, examples })
}

pub(super) fn built(program: Program, id: u32) -> Output {
    let arity = program.plan.arity();
    let mut ops = vec!["check", "focus", "graph", "prove", "image", "compare"];
    if !program.examples.is_empty() {
        ops.extend(["improve", "examples"])
    }
    let next = match example(&program)? {
        Some(row) => json!({"call":"run","ref":id,"args":[row[0]]}),
        None => json!({"call":"focus","ref":id}),
    };
    let first = json!({"arity":arity,"examples":program.examples.len(),"next":next,"ops":ops});
    Ok((vec![first], Retained::Program(Box::new(program))))
}

fn compare(a: &crate::Plan, b: &crate::Plan) -> Output {
    let (method, counterexample) = if a.positive_affine() && b.positive_affine() {
        let mut failed = None;
        for v in [0u64, 1] {
            if a.eval_with(&[v], &[]).ok() != b.eval_with(&[v], &[]).ok() {
                failed = Some(vec![v]);
                break;
            }
        }
        ("two_points", failed)
    } else {
        let q = a.comparison(b)?;
        let failed = crate::extension::witness(&q, a.arity())?;
        if let Some(args) = &failed
            && a.eval_with(args, &[]).ok() == b.eval_with(args, &[]).ok()
        {
            return Err((34, 5));
        }
        ("QF_BV", failed)
    };
    rows(vec![
        json!({"equal":counterexample.is_none(),"method":method,"counterexample":counterexample}),
    ])
}

fn focus(program: &Program, args: &[Value]) -> Output {
    let g = &program.plan.graph;
    let idx = |v: &Value| {
        v.as_u64()
            .and_then(|x| usize::try_from(x).ok())
            .ok_or((27, 0))
    };
    let (start, depth) = match args {
        [] => (g.roots[0][1], 1),
        [node] => (idx(node)?, 1),
        [node, d] => (idx(node)?, idx(d)?),
        _ => return Err((25, args.len())),
    };
    if start >= g.code.len() || depth > 4 {
        return Err((25, 0));
    }
    let mut queue = vec![(start, depth)];
    let mut out = vec![];
    while out.len() < queue.len() {
        let (i, remaining) = queue[out.len()];
        let crate::Op(op, a, b) = g.code[i];
        let value = match op {
            1 => json!([i, "const", "u64", a]),
            10 => json!([i, "arg", "u64", a]),
            32..=46 => {
                let parents = [a as usize, b as usize];
                if remaining > 0 {
                    for node in parents {
                        if !queue.iter().any(|&(j, _)| j == node) {
                            queue.push((node, remaining - 1));
                        }
                    }
                }
                let ty = if crate::signature(op).unwrap()[2] == 4 {
                    "bit"
                } else {
                    "u64"
                };
                json!([i, OPS[op as usize - 32], ty, parents])
            }
            _ => return Err((26, i)),
        };
        out.push(value)
    }
    rows(out)
}

fn packed(agent: &Agent, id: u8, args: &[Value]) -> Output {
    let mut data = Vec::new();
    let width;
    if id == 67 || id == 68 {
        let items = if id == 68 {
            let [earned, has, pairs] = args else {
                return Err((25, 0));
            };
            let items = array(pairs, 2)?;
            data.extend_from_slice(&(items.len() as u32).to_le_bytes());
            for x in [earned, has] {
                data.extend_from_slice(&x.as_u64().ok_or((27, 0))?.to_le_bytes())
            }
            width = 7;
            items
        } else {
            data.extend_from_slice(&(args.len() as u32).to_le_bytes());
            width = 2;
            args
        };
        for (i, item) in items.iter().enumerate() {
            let pair = numbers(item, 2).map_err(|(e, _)| (e, i))?;
            if pair[1] > 1 {
                return Err((27, i));
            }
            data.extend_from_slice(&pair[0].to_le_bytes());
            data.push(pair[1] as u8);
        }
    } else {
        let sig = &Catalog::get()?.index[1][id as usize];
        let n = sig[2].as_u64().unwrap() as usize + usize::from(id == 4);
        width = array(&sig[5][3], 0)?.len();
        let mut add = |row: &[Value], i| -> R<()> {
            if row.len() != n {
                return Err((25, i));
            }
            for x in row {
                data.extend_from_slice(&x.as_u64().ok_or((27, i))?.to_le_bytes());
            }
            Ok(())
        };
        if args.first().is_some_and(Value::is_array) {
            for (i, row) in args.iter().enumerate() {
                add(array(row, i)?, i)?
            }
        } else {
            add(args, 0)?
        }
    }
    let out = agent.packed(id, &data)?;
    rows(
        out.chunks_exact(8 * width)
            .map(|b| {
                json!(
                    b.as_chunks::<8>()
                        .0
                        .iter()
                        .map(|x| u64::from_le_bytes(*x))
                        .collect::<Vec<_>>()
                )
            })
            .collect(),
    )
}

fn ledger(args: &[Value]) -> Output {
    use crate::book::tape::{ALL, columns};
    let (mask, args) = match args {
        [n, rest @ ..] if n.is_number() => {
            if rest.is_empty() {
                return Err((25, 0));
            }
            (columns(n.as_u64().ok_or((27, 0))?)?, rest)
        }
        _ => (ALL, args),
    };
    let mut book = crate::book::Book::<64, true>::default();
    let mut out = Vec::with_capacity(args.len());
    for (i, item) in args.iter().enumerate() {
        let [op, a, b, n] = array(item, i)? else {
            return Err((25, i));
        };
        let id = if let Some(op) = op.as_u64() {
            op
        } else {
            EVENTS.iter().position(|s| op == s).ok_or((0, i))? as u64
        };
        let word = |v: &Value| v.as_u64().ok_or((27, i));
        let receipt = book.apply([id, word(a)?, word(b)?, word(n)?])?;
        let mut selected = Vec::with_capacity(mask.count_ones() as usize);
        let mut flags = mask;
        while flags != 0 {
            selected.push(Value::from(receipt[flags.trailing_zeros() as usize]));
            flags &= flags - 1;
        }
        out.push(Value::Array(selected));
    }
    rows(out)
}

impl Context {
    pub(super) fn dispatch(&self, agent: &Agent, q: &Value, id: u32) -> Output {
        let Some(cmd) = q.get("call") else {
            let needle = match q.get("q") {
                None => String::new(),
                Some(s) => s
                    .as_str()
                    .filter(|x| x.len() <= 64 && x.is_ascii())
                    .ok_or((27, 0))?
                    .to_ascii_lowercase(),
            };
            if let Some(term) = needle.strip_prefix('?') {
                return Ok((
                    capabilities::shorthand(capabilities::Scope::new(agent, self), term)?,
                    Retained::Lookup,
                ));
            }
            if needle == "find" {
                return Ok((vec![describe("find", None)?], Retained::Lookup));
            }
            let active = self
                .cache
                .iter()
                .rev()
                .take(super::SLOTS - 1)
                .find_map(|r| match &r.retained {
                    Retained::Program(program) => Some((r.id, program.as_ref())),
                    _ => None,
                });
            if needle == "restore"
                && let Some(image) = self
                    .cache
                    .iter()
                    .rev()
                    .take(super::SLOTS - 1)
                    .find(|r| matches!(r.retained, Retained::Image))
            {
                return rows(vec![
                    json!({"example":{"call":"restore","args":{"get":image.id}},"out":"program"}),
                ]);
            }
            let mut hits = vec![];
            let host = if agent.work.is_some() {
                HOST.as_slice()
            } else {
                &[]
            };
            let names = FLOW.iter().chain(&JOBS).chain(host);
            if needle.is_empty() {
                return rows(names.map(|v| json!(v)).collect());
            }
            if let Some(name) = names.clone().find(|&&name| name == needle) {
                return rows(vec![describe(name, active)?]);
            }
            for &name in names {
                let entry = describe(name, active)?;
                if name.contains(&needle)
                    || entry.to_string().to_ascii_lowercase().contains(&needle)
                {
                    hits.push(entry)
                }
            }
            for op in operators() {
                if op[0].as_str().unwrap().contains(&needle) {
                    hits.push(json!({"operator":op,"q":"compile"}))
                }
            }
            for name in EVENTS {
                if name.contains(&needle) {
                    hits.push(json!({"event":name,"q":"ledger"}))
                }
            }
            if hits.is_empty() {
                return Ok((capabilities::fallback(&needle)?, Retained::Lookup));
            }
            return rows(hits);
        };
        let name = cmd.as_str().ok_or((27, 0))?;
        if name == "repack" {
            if let Some(id) = q.get("ref") {
                let Retained::Packet(data) = &self.record(id)?.retained else {
                    return Err((36, 0));
                };
                let [at, n] = array(&q["args"], 0)? else {
                    return Err((27, 0));
                };
                let at = at
                    .as_u64()
                    .filter(|n| *n < data.len() as u64)
                    .ok_or((25, 0))? as usize;
                let n = n.as_u64().filter(|n| (1..=512).contains(n)).ok_or((4, 1))? as usize;
                return Ok((
                    vec![json!([
                        at,
                        hex::encode(&data[at..(at + n).min(data.len())])
                    ])],
                    Retained::Lookup,
                ));
            }
            let result = crate::target::pack(array(&q["args"], 0)?)?;
            let wire = serde_json::to_vec(&result[1]).unwrap();
            if wire.len() > 1 << 20 {
                return Err((4, 0));
            }
            return Ok((
                vec![
                    json!([result[1][0], result[2][0], result[2][1]]),
                    result[3].clone(),
                    result[4].clone(),
                ],
                Retained::Packet(wire),
            ));
        }
        if name == "pattern" {
            if let Some(id) = q.get("ref") {
                let Retained::Pattern(p) = &self.record(id)?.retained else {
                    return Err((36, 0));
                };
                let result = p.read(&q["args"], 512)?;
                return Ok((
                    vec![serde_json::to_value(result).map_err(|_| (13, 0))?],
                    Retained::Lookup,
                ));
            }
            let plan = crate::target::Pattern::compile(&q["args"], None)?;
            let summary = plan.summary();
            return Ok((
                vec![json!([summary[1], summary[2]]), summary[3].clone()],
                Retained::Pattern(Box::new(plan)),
            ));
        }
        let program_call = needs_program(name);
        if (!program_call && q.get("ref").is_some())
            || (matches!(
                name,
                "events" | "operators" | "examples" | "graph" | "prove" | "image"
            ) && q.get("args").is_some())
        {
            return Err((27, 0));
        }
        let args = self.args(q)?;
        let args = array(&args, 0)?;
        if args.len() > 4096 {
            return Err((4, args.len()));
        }
        if HOST.contains(&name) {
            let host = agent.work.as_ref().ok_or((28, 0))?;
            if matches!(name, "claim_issue" | "release_issue")
                && (!q["args"].is_array() || q.get("take").is_some_and(|v| v == 0))
            {
                return Err((27, 0));
            }
            return rows(host.invoke(agent, name, args)?);
        }
        if let Some(j) = JOBS.iter().position(|s| *s == name) {
            return packed(agent, j as u8, args);
        }
        match name {
            "checks" => {
                if let [op, rest @ ..] = args
                    && op == "lower"
                    && !rest.is_empty()
                {
                    return rows(crate::checks::purchase::lower(rest)?);
                }
                if let [op, rest @ ..] = args
                    && op == "choose"
                {
                    return rows(crate::checks::choice::choose(rest)?);
                }
                if let [op, subject, reference] = args
                    && op == "relative"
                {
                    return rows(crate::checks::relative(subject, reference)?);
                }
                if let [op, rest @ ..] = args
                    && op == "observed"
                {
                    return rows(crate::checks::observed(rest)?);
                }
                if let [Value::String(k)] = args {
                    let v = crate::checks::schema().get(k).ok_or((27, 0))?;
                    return rows(v.as_array().cloned().unwrap_or_else(|| vec![v.clone()]));
                }
                rows(vec![crate::checks::run(args)?])
            }
            "impact" => Ok((
                impact::query(self.impact.as_deref(), args)?,
                Retained::Lookup,
            )),
            "find" => Ok((
                capabilities::ask(capabilities::Scope::new(agent, self), args)?,
                Retained::Lookup,
            )),
            "cost" => {
                let [now, prev] = args else {
                    return Err((25, args.len()));
                };
                let report = crate::actions::cost::rank(now, prev)?;
                let top: Vec<_> = array(&report[2], 0)?
                    .iter()
                    .map(|v| v[0][1].clone())
                    .collect();
                let mut data = vec![json!(top)];
                data.extend_from_slice(array(&report[1], 0)?);
                rows(data)
            }
            "price" | "quote" => packed(agent, if name == "price" { 67 } else { 68 }, args),
            "ledger" => ledger(args),
            "operators" => rows(operators()),
            "events" => rows(EVENTS.iter().map(|s| json!(s)).collect()),
            "restore" => built(Program::chunks(&agent.session.daemon, args)?, id),
            "compile" => {
                let key = serde_json::to_vec(args).unwrap();
                let plan = agent
                    .session
                    .daemon
                    .build(Kind::Graph, &key, || compile(&agent.bank, args))?;
                built(
                    Program {
                        plan,
                        examples: vec![],
                    },
                    id,
                )
            }
            "learn" => built(learn(agent, args.to_vec())?, id),
            _ => {
                if !FLOW.contains(&name) {
                    return Err((28, 0));
                }
                let recipe = match &self.record(&q["ref"])?.retained {
                    Retained::Program(program) => program.as_ref(),
                    Retained::Feedback(examples) if name == "improve" && args.is_empty() => {
                        return built(learn(agent, examples.clone())?, id);
                    }
                    _ => return Err((36, 0)),
                };
                let p = &recipe.plan;
                if name != "run" {
                    agent.session.daemon.touch(p);
                }
                match name {
                    "compare" => {
                        let [id] = args else {
                            return Err((25, args.len()));
                        };
                        let Retained::Program(other) = &self.record(id)?.retained else {
                            return Err((36, 0));
                        };
                        compare(p, &other.plan)
                    }
                    "prove" => {
                        let wasm = p.wasm()?;
                        let proof = p.obligation(&wasm)?;
                        let answer = crate::extension::solver(&proof)?;
                        if answer != b"unsat\n" {
                            return Err((34, 2));
                        }
                        rows(vec![json!({"dag_eq_wasm":true,"bytes":wasm.len()})])
                    }
                    "examples" => rows(recipe.examples.clone()),
                    "improve" => {
                        if recipe.examples.is_empty() {
                            return Err((30, 0));
                        }
                        let mut examples = recipe.examples.clone();
                        examples.extend_from_slice(args);
                        built(learn(agent, examples)?, id)
                    }
                    "image" => Ok((
                        recipe
                            .image()?
                            .chunks(32)
                            .map(|s| json!(hex::encode(s)))
                            .collect(),
                        Retained::Image,
                    )),
                    "focus" => focus(recipe, args),
                    "graph" => rows(array(&p.graph()[2], 0)?.to_vec()),
                    "run" => {
                        let mut kernel = agent.session.daemon.kernel(p)?;
                        let mut result = Vec::with_capacity(args.len());
                        for (i, x) in args.iter().enumerate() {
                            let input = numbers(x, p.arity()).map_err(|(e, _)| (e, i))?;
                            result.push(json!(kernel.apply(&input).map_err(|(e, _)| (e, i))?));
                        }
                        rows(result)
                    }
                    "check" => {
                        if args.is_empty() {
                            return Err((25, 0));
                        }
                        for (i, row) in args.iter().enumerate() {
                            let [xs, expected] = array(row, i)? else {
                                return Err((25, i));
                            };
                            let numeric = p.graph.roots[0][0] == 0;
                            if (numeric && !expected.is_u64())
                                || (!numeric && !expected.is_boolean())
                            {
                                return Err((3, i));
                            }
                            let got = match p.eval_with(&numbers(xs, p.arity())?, &[]) {
                                Ok(output) => output[0][1].clone(),
                                Err((7, _)) => Value::Null,
                                Err(e) => return Err(e),
                            };
                            if got != *expected {
                                let mut report = json!({"ok":false,"at":i,"got":got});
                                if (1..16).contains(&recipe.examples.len()) {
                                    let mut history = recipe.examples.clone();
                                    history.push(row.clone());
                                    report["next"] = json!({"call":"improve","ref":id});
                                    return Ok((vec![report], Retained::Feedback(history)));
                                }
                                return rows(vec![report]);
                            }
                        }
                        rows(vec![json!({"ok":true,"n":args.len()})])
                    }
                    _ => Err((28, 0)),
                }
            }
        }
    }
}
