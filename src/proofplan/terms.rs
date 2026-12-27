use super::*;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Datum {
    Bool(bool),
    Amount(u64),
}

impl Datum {
    fn parse(sort: &str, value: &Value) -> Option<Self> {
        Some(match (sort, nat(value)?) {
            ("amount", n) => Self::Amount(n),
            ("bool", b @ 0..=1) => Self::Bool(b == 1),
            _ => return None,
        })
    }
}

type Origins<'a> = BTreeMap<Id, (&'a str, Datum)>;

fn assumption(v: &Value) -> Option<(Id, (&str, Datum))> {
    let [key, digest, sort, value] = row(v)?;
    Some((
        id(key)?,
        (hex(digest, 64)?, Datum::parse(sort.as_str()?, value)?),
    ))
}

fn origins(v: &Value) -> Option<Origins<'_>> {
    let mut table = BTreeMap::new();
    for item in list(v, LIMIT)? {
        let (lemma, origin) = assumption(item)?;
        if table.insert(lemma, origin).is_some() {
            return None;
        }
    }
    Some(table)
}

enum Rule<'a> {
    Literal(Datum),
    Axiom(Id, (&'a str, Datum)),
    Apply(&'a str),
    Claim(Id),
}

impl<'a> Rule<'a> {
    fn parse(kind: &'a Value, arg: &'a Value) -> Option<Self> {
        let name = kind.as_str()?;
        Some(match name {
            "amount" | "bool" => Self::Literal(Datum::parse(name, arg)?),
            "axiom" => {
                let (lemma, origin) = assumption(arg)?;
                Self::Axiom(lemma, origin)
            }
            "claim" => Self::Claim(id(arg)?),
            "add" | "sub" | "eq" | "and" | "not" if arg.is_null() => Self::Apply(name),
            _ => return None,
        })
    }

    fn apply(&self, args: &[Datum], allowed: &Origins) -> Result<Datum, &'static str> {
        use Datum::*;
        match (self, args) {
            (Self::Literal(v), []) => Ok(*v),
            (Self::Axiom(k, origin), []) => {
                if allowed.get(k) == Some(origin) {
                    Ok(origin.1)
                } else {
                    Err("origin")
                }
            }
            (Self::Claim(_), [Bool(v)]) => Ok(Bool(*v)),
            (Self::Apply("add"), [Amount(a), Amount(b)]) => a
                .checked_add(*b)
                .filter(|&n| n <= MAX)
                .map(Amount)
                .ok_or("range"),
            (Self::Apply("sub"), [Amount(a), Amount(b)]) => {
                a.checked_sub(*b).map(Amount).ok_or("range")
            }
            (Self::Apply("eq"), [a, b])
                if std::mem::discriminant(a) == std::mem::discriminant(b) =>
            {
                Ok(Bool(a == b))
            }
            (Self::Apply("and"), [Bool(a), Bool(b)]) => Ok(Bool(*a && *b)),
            (Self::Apply("not"), [Bool(a)]) => Ok(Bool(!a)),
            (Self::Literal(_) | Self::Axiom(..), _) => Err("arity"),
            (Self::Apply("not") | Self::Claim(_), _) if args.len() != 1 => Err("arity"),
            (Self::Apply(name), _) if *name != "not" && args.len() != 2 => Err("arity"),
            _ => Err("sort"),
        }
    }
}

struct Proof<'a> {
    dag: Dag,
    nodes: BTreeMap<Id, (Rule<'a>, &'a Value)>,
}

impl<'a> Proof<'a> {
    fn load(v: &'a Value) -> Option<Self> {
        let mut nodes = BTreeMap::new();
        let mut dag = Dag::default();
        for term in list(v, LIMIT)? {
            let [key, name, arg, parents] = row(term)?;
            let key = id(key)?;
            dag.add(key, parents)?;
            nodes.insert(key, (Rule::parse(name, arg)?, term));
        }
        Some(Self { dag, nodes })
    }

    fn infer(&self, order: &[Id], allowed: &Origins) -> Result<Datum, (Id, &'static str)> {
        let mut values = BTreeMap::new();
        for &key in order {
            let premises = self.dag.deps[&key]
                .iter()
                .map(|k| values[k])
                .collect::<Vec<Datum>>();
            let conclusion = self.nodes[&key]
                .0
                .apply(&premises, allowed)
                .map_err(|cause| (key, cause))?;
            values.insert(key, conclusion);
        }
        order
            .last()
            .and_then(|k| values.get(k))
            .copied()
            .ok_or((0, "missing"))
    }
}

pub(super) fn report(name: &str, terms: &Value, root: &Value, allow: &Value) -> Option<Value> {
    let proof = Proof::load(terms)?;
    let root = id(root)?;
    let allowed = origins(allow)?;
    let order = match proof.dag.order(Some(root)) {
        Ok(order) => order,
        Err(bad) => return Some(json!(bad)),
    };
    let mut origins = BTreeMap::new();
    let mut blocked = vec![];
    for &key in &order {
        if let Rule::Axiom(lemma, origin) = proof.nodes[&key].0 {
            if allowed.get(&lemma) == Some(&origin) {
                origins.insert(lemma, origin.0);
            } else {
                blocked.push(key);
            }
        }
    }
    if name == "ep_axioms" {
        return Some(json!([origins.into_iter().collect::<Vec<_>>(), blocked]));
    }
    let result = proof.infer(&order, &allowed);
    if name == "ep_failure" {
        let (bad, reason) = match result {
            Err(failure) => failure,
            Ok(Datum::Bool(false)) => (root, "counterexample"),
            Ok(_) => return Some(json!(["none", null, []])),
        };
        let trace = proof.dag.order(Some(bad)).ok()?;
        let rows = trace
            .iter()
            .map(|key| proof.nodes[key].1)
            .collect::<Vec<_>>();
        return Some(json!([reason, bad, rows]));
    }
    let label = if origins.is_empty() {
        "derived"
    } else {
        "conditional"
    };
    Some(match result {
        Ok(Datum::Amount(n)) => json!([label, "amount", n]),
        Ok(Datum::Bool(false)) => json!(["counterexample", "bool", 0]),
        Ok(Datum::Bool(true)) => json!([label, "bool", 1]),
        Err((key, why)) => json!(["blocked", key, why]),
    })
}

pub(super) fn queue(goals: &Value, terms: &Value, checked: &Value) -> Option<Value> {
    let mut dag = Dag::default();
    let mut pins = BTreeMap::new();
    for goal in list(goals, LIMIT)? {
        let [k, deps, sha] = row(goal)?;
        let k = id(k)?;
        dag.add(k, deps)?;
        pins.insert(k, hex(sha, 64)?);
    }
    if pins.is_empty() {
        return None;
    }
    let order = dag.order(None).ok()?;
    let proof = Proof::load(terms)?;
    let mut done = Ids::new();
    let mut seen = BTreeMap::new();
    for record in list(checked, LIMIT)? {
        let [goal, root] = row(record)?;
        let (goal, root) = (id(goal)?, id(root)?);
        if !dag.deps.contains_key(&goal) || seen.insert(goal, root).is_some_and(|old| old != root) {
            return None;
        }
        if !matches!(proof.nodes.get(&root),Some((Rule::Claim(id),_)) if *id==goal) {
            continue;
        }
        let Ok(path) = proof.dag.order(Some(root)) else {
            continue;
        };
        let bound = path.iter().map(|k| proof.nodes[k].1).collect::<Vec<_>>();
        if crate::library::hash(&json!(bound)) == pins[&goal]
            && proof.infer(&path, &Origins::new()) == Ok(Datum::Bool(true))
        {
            done.insert(goal);
        }
    }
    Some(json!(
        order
            .into_iter()
            .filter(|k| !done.contains(k))
            .collect::<Vec<_>>()
    ))
}
