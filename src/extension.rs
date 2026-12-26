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
fn digest(q: &str) -> String {
    hex::encode(Sha256::digest(q.as_bytes()))
}

fn packet(bank: &Bank, p: &Product) -> R<String> {
    let nodes = crate::link::expanded(bank, p)?;
    let artifact = p.plan.artifact();
    let code = &artifact[2];
    let roots = &artifact[3];
    let graph = &artifact[5];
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
fn prove(bank: &Bank, p: &Product, q: &Product) -> R<String> {
    let mut code = include_str!("../proof/Machine.lean").to_string();
    for source in [
        include_str!("../proof/Validation.lean"),
        include_str!("../proof/Wire.lean"),
        include_str!("../proof/Closure.lean"),
    ] {
        code.push_str(source.split_once('\n').unwrap().1)
    }
    let a = packet(bank, p)?;
    let b = packet(bank, q)?;
    code.push_str(&format!("\nopen Zyme\ndef ps : List Packet := [{a},{b}]\ntheorem certified : ∀ q ∈ ps, Preserves q := extension_set ps (by decide +kernel)\n#eval (47 : Nat)\n"));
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
    Ok(digest(&code))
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
    fn check(self, p: &Product) -> R<Decision> {
        match solver(&self.query)?.as_slice() {
            b"unsat\n" => (),
            b"sat\n" => {
                let n = p.plan.arity();
                let mut args = vec![];
                if n != 0 {
                    let names = (0..n)
                        .map(|i| format!("p{i}"))
                        .collect::<Vec<_>>()
                        .join(" ");
                    let query = format!("{}(get-value ({names}))\n", self.query);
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
            _ => return Err((34, 2)),
        }
        let wasm = self.candidate.plan.wasm()?;
        let obligation = self.candidate.plan.obligation(&wasm)?;
        if solver(&obligation)? != b"unsat\n" {
            return Err((34, 6));
        }
        let kernel = prove(&self.next, p, &self.candidate)?;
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
pub(super) fn extend(bank: &mut Bank, job: &Value, def: &Value) -> R<Value> {
    let p = reference(bank, job)?;
    match Trial::create(bank, &p, def)?.check(&p)? {
        Decision::Refuted(v) => Ok(json!([47, 0, v])),
        Decision::Accepted(next, v) => {
            *bank = next;
            Ok(v)
        }
    }
}
pub(super) fn evolve(
    bank: &mut Bank,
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
        match Trial::create(bank, &p, &r[2])?.check(&p)? {
            Decision::Refuted(v) => {
                history.push(json!([frame[1], v]));
                if v[3].is_null() {
                    return Ok(json!([48, 0, history, [-1, 7, 0]]));
                }
                cases.push(json!([v[2], v[3][0][1]]))
            }
            Decision::Accepted(next, v) => {
                *bank = next;
                history.push(json!([frame[1], null]));
                return Ok(json!([48, 1, history, v]));
            }
        }
    }
    Ok(json!([48, 0, history, [-1, 32, left]]))
}
