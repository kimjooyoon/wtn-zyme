use crate::{
    R,
    library::{Bank, Product, array, hash},
    session::numbers,
};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    io::Write,
    process::{Command, Stdio},
};

fn run(bin: &str, args: &[&str], input: &str) -> R<Vec<u8>> {
    let mut child = Command::new(bin)
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|_| (34, 0))?;
    let sent = child
        .stdin
        .take()
        .ok_or((34, 0))?
        .write_all(input.as_bytes());
    let output = child.wait_with_output().map_err(|_| (34, 1))?;
    if sent.is_err() || !output.status.success() {
        return Err((34, 2));
    }
    Ok(output.stdout)
}
pub(crate) fn solver(q: &str) -> R<Vec<u8>> {
    run("z3", &["-T:10", "-in"], q)
}
pub(super) fn witness(q: &str, n: usize) -> R<Option<Vec<u64>>> {
    match solver(q)?.as_slice() {
        b"unsat\n" => Ok(None),
        b"sat\n" => {
            let mut args = vec![];
            if n != 0 {
                let names = (0..n)
                    .map(|i| format!("p{i}"))
                    .collect::<Vec<_>>()
                    .join(" ");
                let query = format!("{}(get-value ({names}))\n", q);
                let output = String::from_utf8(solver(&query)?).map_err(|_| (34, 4))?;
                let parts: Vec<_> = output
                    .split(['(', ')', ' ', '\n', '\r', '\t'])
                    .filter(|s| !s.is_empty())
                    .collect();
                if parts.len() != 1 + 2 * n || parts[0] != "sat" {
                    return Err((34, 4));
                }
                for (i, kv) in parts[1..].as_chunks::<2>().0.iter().enumerate() {
                    if kv[0] != format!("p{i}") {
                        return Err((34, 4));
                    }
                    args.push(
                        u64::from_str_radix(kv[1].strip_prefix("#x").ok_or((34, 4))?, 16)
                            .map_err(|_| (34, 4))?,
                    );
                }
            }
            Ok(Some(args))
        }
        _ => Err((34, 2)),
    }
}

fn digest(q: &str) -> String {
    hex::encode(Sha256::digest(q.as_bytes()))
}

fn packet(bank: &Bank, p: &Product) -> R<String> {
    let nodes = crate::link::expanded(bank, p)?;
    let code = serde_json::to_string(
        &p.plan
            .graph
            .code
            .iter()
            .map(|op| (op.0, op.1, op.2))
            .collect::<Vec<_>>(),
    )
    .unwrap();
    let roots = serde_json::to_string(&p.plan.graph.roots).unwrap();
    let graph = p.plan.graph();
    let mut labels = vec![];
    for item in array(&graph[2], 0)? {
        let [a, b, c, d, e, f] = array(item, 0)? else {
            return Err((23, 0));
        };
        labels.push(format!("({a},{b},{c},{d},{e},{f})"))
    }
    Ok(format!(
        "⟨{nodes:?},{:?},{},{code},{roots},[{}],{}⟩",
        p.src,
        p.plan.arity(),
        labels.join(","),
        graph[3]
    ))
}
const THEOREM: &str =
    "\ntheorem certified : ∀ q ∈ ps, Preserves q := extension_set ps (by decide +kernel)\n";
const START: &str = "\nopen Zyme\ndef ps : List Packet := ";
const END: &str = "#eval (47 : Nat)\n";

fn base() -> &'static str {
    static BASE: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    BASE.get_or_init(|| {
        let mut s = include_str!("../proof/Machine.lean").to_string();
        for f in [
            include_str!("../proof/Validation.lean"),
            include_str!("../proof/Wire.lean"),
            include_str!("../proof/Closure.lean"),
        ] {
            s.push_str(f.split_once('\n').unwrap().1)
        }
        s
    })
}

fn canonical(instance: &str) -> String {
    static PRE: std::sync::OnceLock<Sha256> = std::sync::OnceLock::new();
    let sha = PRE.get_or_init(|| Sha256::new().chain_update(base()).chain_update(START));
    hex::encode(
        sha.clone()
            .chain_update(instance)
            .chain_update(THEOREM)
            .chain_update(END)
            .finalize(),
    )
}

#[derive(Default)]
pub(super) struct Cache(std::collections::VecDeque<Box<str>>);

struct Batch<'a> {
    cache: &'a mut Cache,
    pending: Vec<Box<str>>,
}
impl<'a> Batch<'a> {
    fn new(cache: &'a mut Cache) -> Self {
        Self {
            cache,
            pending: vec![],
        }
    }
    fn has(&self, instance: &str) -> bool {
        self.cache
            .0
            .iter()
            .chain(&self.pending)
            .any(|s| &**s == instance)
    }
    fn certify(self) -> R<()> {
        if self.pending.is_empty() {
            return Ok(());
        }
        let mut code = String::from("import Init\n");
        code.push_str(base().strip_prefix("import Std\n").ok_or((34, 3))?);
        for (i, instance) in self.pending.iter().enumerate() {
            code.push_str(&format!("\nnamespace Admission{i}"));
            code.push_str(START);
            code.push_str(instance);
            code.push_str(THEOREM);
            code.push_str(&format!("end Admission{i}\n"));
        }
        code.push_str(END);
        if run(
            "lean",
            &[
                "+leanprover/lean4:v4.34.1",
                "-DwarningAsError=true",
                "--stdin",
            ],
            &code,
        )? != b"47\n"
        {
            return Err((34, 3));
        }
        for instance in self.pending {
            if instance.len() <= 16384 {
                if self.cache.0.len() == 8 {
                    self.cache.0.pop_front();
                }
                self.cache.0.push_back(instance);
            }
        }
        Ok(())
    }
}

struct Trial {
    next: Bank,
    key: String,
    candidate: Product,
    query: String,
}
impl Trial {
    fn create(bank: &Bank, p: &Product, def: &Value) -> R<Self> {
        let mut next = bank.clone();
        let key = next.insert(def.clone())?;
        let f = next.get(&key)?;
        if f.effects != 0 || f.inputs.iter().any(|&t| t != 1) {
            return Err((26, 1));
        }
        let n = f.inputs.len();
        let mut body: Vec<Value> = (0..n).map(|i| json!([10, i])).collect();
        let mut call = vec![12, 0];
        call.extend(0..n);
        body.push(json!(call));
        body.push(json!([if f.output == 1 { 48 } else { 54 }, n]));
        let candidate = next.product(&json!([1, 0, [key], body]))?;
        let query = p.plan.comparison(&candidate.plan)?;
        Ok(Self {
            next,
            key,
            candidate,
            query,
        })
    }
    fn check(self, p: &Product, batch: &mut Batch<'_>) -> R<Decision> {
        let a = packet(&self.next, p)?;
        let b = packet(&self.next, &self.candidate)?;
        let instance = format!("[{a},{b}]");
        let known = batch.has(&instance);
        if !known && let Some(args) = witness(&self.query, p.plan.arity())? {
            let a = p.plan.eval_with(&args, &[]).ok();
            let b = self.candidate.plan.eval_with(&args, &[]).ok();
            if a == b {
                return Err((34, 5));
            }
            return Ok(Decision::Refuted(json!([
                self.key,
                digest(&self.query),
                args,
                a,
                b
            ])));
        }
        let wasm = self.candidate.plan.wasm()?;
        let obligation = self.candidate.plan.obligation(&wasm)?;
        if !known && solver(&obligation)? != b"unsat\n" {
            return Err((34, 6));
        }
        let kernel = canonical(&instance);
        if !known {
            batch.pending.push(instance.into_boxed_str());
        }
        let evidence = json!([
            1,
            hash(&p.spec),
            self.key,
            kernel,
            digest(&self.query),
            digest(&obligation),
            hex::encode(Sha256::digest(&wasm))
        ]);
        let reply = json!([
            47,
            1,
            self.key,
            hash(&evidence),
            evidence,
            self.next.inspect(&json!(self.key))?[2],
            self.candidate.spec
        ]);
        Ok(Decision::Accepted(self.next, reply))
    }
}
enum Decision {
    Refuted(Value),
    Accepted(Bank, Value),
}
fn reference(bank: &Bank, job: &Value) -> R<Product> {
    let p = bank.product(job)?;
    if p.plan.effects() != 0
        || p.plan.graph.roots.len() != 1
        || !matches!(p.plan.graph.roots[0][0], 0 | 9)
    {
        return Err((26, 0));
    }
    crate::link::expanded(bank, &p)?;
    Ok(p)
}
pub(super) fn restore(entries: &[Value], cache: &mut Cache) -> R<Bank> {
    if entries.len() > 8 {
        return Err((4, 3));
    }
    let mut bank = Bank::standard()?;
    let mut batch = Batch::new(cache);
    for (i, step) in entries.iter().enumerate() {
        let [job, proof] = array(step, i)? else {
            return Err((27, i));
        };
        if proof[0] != 47 || proof[1] != 1 {
            return Err((31, i));
        }
        let p = reference(&bank, job)?;
        let trial = Trial::create(&bank, &p, &proof[5])?;
        let Decision::Accepted(next, reply) = trial.check(&p, &mut batch)? else {
            return Err((31, i));
        };
        if *proof != reply {
            return Err((31, i));
        }
        bank = next;
    }
    batch.certify()?;
    Ok(bank)
}
pub(super) fn extend(bank: &mut Bank, cache: &mut Cache, job: &Value, def: &Value) -> R<Value> {
    let mut batch = Batch::new(cache);
    let p = reference(bank, job)?;
    match Trial::create(bank, &p, def)?.check(&p, &mut batch)? {
        Decision::Refuted(v) => Ok(json!([47, 0, v])),
        Decision::Accepted(next, v) => {
            batch.certify()?;
            *bank = next;
            Ok(v)
        }
    }
}
pub(super) fn evolve(
    bank: &mut Bank,
    cache: &mut Cache,
    job: &Value,
    rows: &Value,
    constants: &Value,
    ops: &Value,
    limit: &Value,
) -> R<Value> {
    let p = reference(bank, job)?;
    let seed = array(rows, 2)?;
    let n = p.plan.arity();
    if !(2..=16).contains(&seed.len()) || !(1..=8).contains(&n) {
        return Err((4, 2));
    }
    let mut left = limit
        .as_u64()
        .filter(|u| (1..=100000).contains(u))
        .ok_or((4, 5))?;
    let mut cases = vec![];
    for row in seed {
        let r = p.plan.eval_with(&numbers(row, n)?, &[])?;
        cases.push(json!([row, r[0][1]]))
    }
    let mut history = vec![];
    while left > 0 && cases.len() <= 16 {
        let frame = crate::synthesis::report(bank, &json!(cases), constants, ops, &json!(left))?;
        let r = &frame[2];
        if r[0] != 24 {
            return Ok(json!([48, 0, history, r]));
        }
        let attempts = r[1]
            .as_u64()
            .filter(|x| *x > 0 && *x <= left)
            .ok_or((32, 0))?;
        left -= attempts;
        let mut batch = Batch::new(cache);
        match Trial::create(bank, &p, &r[2])?.check(&p, &mut batch)? {
            Decision::Refuted(v) => {
                history.push(json!([frame[1], v]));
                if v[3].is_null() {
                    return Ok(json!([48, 0, history, [-1, 7, 0]]));
                }
                cases.push(json!([v[2], v[3][0][1]]))
            }
            Decision::Accepted(next, v) => {
                batch.certify()?;
                *bank = next;
                history.push(json!([frame[1], null]));
                return Ok(json!([48, 1, history, v]));
            }
        }
    }
    Ok(json!([48, 0, history, [-1, 32, left]]))
}
