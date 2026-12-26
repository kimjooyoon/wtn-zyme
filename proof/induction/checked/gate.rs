use serde_json::{Value, from_value, json};
use wtn_zyme::{Agent, Plan, compile};

#[derive(Debug, PartialEq, Eq)]
pub enum Reject {
    Envelope,
    Search,
    Accounting,
    History,
    Identity,
    Artifact,
    Row(usize),
    Mismatch(usize, Value),
}

type Result<T> = std::result::Result<T, Reject>;

fn ensure(ok: bool, error: Reject) -> Result<()> {
    if ok { Ok(()) } else { Err(error) }
}

pub fn attempts(stats: &Value) -> Result<u64> {
    let counters: [[u64; 6]; 5] = from_value(stats.clone()).map_err(|_| Reject::Accounting)?;
    let mut tried = 0;
    for row in counters {
        let sum: u128 = row[1..].iter().copied().map(u128::from).sum();
        ensure(
            sum == row[0] as u128 && row[0] <= 100_000,
            Reject::Accounting,
        )?;
        tried += row[0];
    }
    Ok(tried)
}

pub struct Product {
    pub history: Vec<Value>,
    pub job: Vec<Vec<u64>>,
    pub src: Vec<u8>,
    pub plan: Plan,
    pub boolean: bool,
}

impl Product {
    pub fn build(history: &[Value], result: &Value) -> Result<Self> {
        ensure(
            result[0] == 24 && result.as_array().is_some_and(|v| v.len() == 4),
            Reject::Search,
        )?;
        ensure((2..=16).contains(&history.len()), Reject::History)?;
        let arity = history[0][0].as_array().ok_or(Reject::History)?.len();
        ensure((1..=8).contains(&arity), Reject::History)?;
        let boolean = history[0][1].is_boolean();
        let tag = if boolean { 4 } else { 1 };
        let end = if boolean { 54 } else { 48 };
        let def = &result[2];
        let tests = history
            .iter()
            .map(|row| json!([row[0], [], row[1]]))
            .collect::<Vec<_>>();
        ensure(
            def == &json!([1, vec![1; arity], tag, 0, [], def[5], tests]),
            Reject::History,
        )?;
        let mut local = Agent::open(None).map_err(|_| Reject::Artifact)?;
        let lock = local
            .request(&json!([16, def]))
            .map_err(|_| Reject::Identity)?;
        ensure(lock == json!([16, result[3]]), Reject::Identity)?;
        let mut job = (0..arity).map(|n| vec![10, n as u64]).collect::<Vec<_>>();
        let mut imported = job.clone();
        imported.push([12, 0].into_iter().chain(0..arity as u64).collect());
        imported.push(vec![end, arity as u64]);
        let module = local
            .request(&json!([19, [1, 0, [lock[1]], imported]]))
            .map_err(|_| Reject::Artifact)?;
        let src: Vec<u8> = from_value(module[1].clone()).map_err(|_| Reject::Artifact)?;
        ensure(
            module == json!([19, src, arity, [], 0, [lock[1]]]),
            Reject::Artifact,
        )?;
        job.extend(from_value::<Vec<Vec<u64>>>(def[5].clone()).map_err(|_| Reject::Artifact)?);
        job.push(vec![end, job.len() as u64 - 1]);
        let flat = local
            .request(&json!([19, [1, 0, [], job]]))
            .map_err(|_| Reject::Artifact)?;
        ensure(flat == json!([19, src, arity, [], 0, []]), Reject::Artifact)?;
        let plan = compile(&src).map_err(|_| Reject::Artifact)?;
        ensure(
            plan.arity() == arity && plan.effects() == 0 && plan.reads().is_empty(),
            Reject::Artifact,
        )?;
        let artifact = plan.artifact();
        ensure(
            local.request(&json!([12, src])) == Ok(json!([12, artifact]))
                && local.request(&json!([4, src])) == Ok(json!([4, plan.graph()]))
                && artifact[5] == plan.graph(),
            Reject::Artifact,
        )?;
        let product = Self {
            history: history.to_vec(),
            job,
            src,
            plan,
            boolean,
        };
        product.review(history)?;
        Ok(product)
    }

    pub fn review(&self, xs: &[Value]) -> Result<()> {
        let n = self.plan.arity();
        let mut inputs = Vec::with_capacity(n * xs.len());
        let mut expected = Vec::with_capacity(xs.len());
        for (i, row) in xs.iter().enumerate() {
            let Some([args, y]) = row.as_array().map(Vec::as_slice) else {
                return Err(Reject::Row(i));
            };
            let values = args.as_array().ok_or(Reject::Row(i))?;
            ensure(values.len() == n, Reject::Row(i))?;
            for x in values {
                inputs.push(x.as_u64().ok_or(Reject::Row(i))?)
            }
            let target = if self.boolean {
                y.as_bool().map(u64::from)
            } else {
                y.as_u64()
            };
            expected.push(target.ok_or(Reject::Row(i))?);
        }
        let mut kernel = self.plan.kernel().map_err(|_| Reject::Artifact)?;
        ensure(kernel.width() == 1, Reject::Artifact)?;
        let mut batch = vec![0; xs.len()];
        let outcome = kernel.batch(&inputs, &mut batch);
        let mut first = None;
        let mut fault = None;
        for (i, args) in inputs.chunks_exact(n).enumerate() {
            let observed = match (kernel.apply(args), self.plan.eval_with(args, &[])) {
                (Ok([x]), Ok(typed)) => {
                    let value = if self.boolean {
                        json!([[5, *x != 0]])
                    } else {
                        json!([[0, x]])
                    };
                    ensure(
                        Value::Array(typed) == value && (!self.boolean || *x <= 1),
                        Reject::Artifact,
                    )?;
                    if fault.is_none() {
                        ensure(batch[i] == *x, Reject::Artifact)?
                    }
                    (*x != expected[i]).then(|| json!([0, x]))
                }
                (Err((7, j)), Err((7, k))) if j == k => {
                    fault.get_or_insert((7, i));
                    Some(json!([-1, 7, j]))
                }
                _ => return Err(Reject::Artifact),
            };
            if let Some(got) = observed {
                first.get_or_insert(Reject::Mismatch(i, got));
            }
        }
        ensure(outcome.err() == fault, Reject::Artifact)?;
        first.map_or(Ok(()), Err)
    }
}

pub fn verify(seed: &[Value], checks: &[Value], budget: u64, reply: &Value) -> Result<Product> {
    let Some([kind, rounds, result]) = reply.as_array().map(Vec::as_slice) else {
        return Err(Reject::Envelope);
    };
    ensure(
        kind == 35
            && (2..=16).contains(&seed.len())
            && (1..=1024).contains(&checks.len())
            && (1..=100_000).contains(&budget),
        Reject::Envelope,
    )?;
    ensure(result[0] == 24, Reject::Search)?;
    let log = rounds.as_array().ok_or(Reject::Envelope)?;
    let (_, earlier) = log.split_last().ok_or(Reject::Envelope)?;
    ensure(seed.len() + earlier.len() <= 16, Reject::History)?;
    let mut history = seed.to_vec();
    let mut left = budget;
    for (round_index, round) in log.iter().enumerate() {
        let Some([stats, key, miss]) = round.as_array().map(Vec::as_slice) else {
            return Err(Reject::Envelope);
        };
        let spent = attempts(stats)?;
        ensure(
            key.is_string() && spent > 0 && spent <= left,
            Reject::Accounting,
        )?;
        left -= spent;
        if round_index == earlier.len() {
            ensure(
                miss.is_null() && key == &result[3] && result[1] == spent,
                Reject::Identity,
            )?;
        } else {
            let Some([index, observed]) = miss.as_array().map(Vec::as_slice) else {
                return Err(Reject::History);
            };
            let i = index
                .as_u64()
                .and_then(|x| usize::try_from(x).ok())
                .ok_or(Reject::History)?;
            let row = checks.get(i).ok_or(Reject::History)?;
            let want = row[1]
                .as_u64()
                .or_else(|| row[1].as_bool().map(u64::from))
                .ok_or(Reject::History)?;
            let differs = match observed.as_array().map(Vec::as_slice) {
                Some([tag, word]) if tag == 0 => word
                    .as_u64()
                    .is_some_and(|v| v != want && (!row[1].is_boolean() || v < 2)),
                Some([tag, code, at]) => tag == -1 && code == 7 && at.is_u64(),
                _ => false,
            };
            ensure(differs && !history.contains(row), Reject::History)?;
            history.push(row.clone());
        }
    }
    let product = Product::build(&history, result)?;
    product.review(checks)?;
    Ok(product)
}
