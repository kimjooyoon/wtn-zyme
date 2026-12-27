type Output = R<(Vec<Value>, Retained)>;
fn call_names(agent:&Agent)->impl Iterator<Item=&'static &'static str> + Clone {
    let host=if agent.work.is_some(){HOST.as_slice()}else{&[]};
    FLOW.iter().chain(&JOBS).chain(host)
}
fn rows(v: Vec<Value>) -> Output {
    Ok((v, Retained::Data))
}

fn quote_fields() -> R<Value> {
    static FIELDS: std::sync::OnceLock<R<Value>> = std::sync::OnceLock::new();
    FIELDS
        .get_or_init(|| {
            let schema: Value =
                serde_json::from_str(include_str!("../../../../ecosystem/protocol.json"))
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
            json!({"example":{"call":"task","args":["match","review"]},"before_create":["match","name|terms|plan"],"run":["run","name|ref|plan","args[]"],"read":["schema","needs","show","recent","edges","links","catalog"],"wire":63,"host":false}),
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
            json!({"example":{"call":"find","args":["append"]},"grammar":{"q":"?"},"why":{"q":"??comments"},"match":[9,"name|terms|plan"]}),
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
