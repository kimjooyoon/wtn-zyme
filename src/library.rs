use crate::{Plan, R, link};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::Arc,
};

pub(super) fn array(v: &Value, i: usize) -> R<&[Value]> {
    v.as_array().map(Vec::as_slice).ok_or((27, i))
}
pub(super) fn byte(v: &Value, i: usize) -> R<u8> {
    v.as_u64().and_then(|x| u8::try_from(x).ok()).ok_or((27, i))
}
pub(super) fn hash(v: &Value) -> String {
    hex::encode(Sha256::digest(serde_json::to_vec(v).unwrap()))
}

pub(super) struct Definition {
    pub inputs: Vec<u8>,
    pub output: u8,
    pub effects: u8,
    pub deps: Vec<String>,
    data: Value,
}
impl Definition {
    pub fn body(&self) -> &[Value] {
        self.data[5].as_array().unwrap()
    }
}

#[derive(Clone, Default)]
pub(super) struct Bank {
    defs: BTreeMap<String, Arc<Definition>>,
    order: Vec<String>,
    base: usize,
    size: usize,
}
pub(super) struct Product {
    pub src: Vec<u8>,
    pub plan: Plan,
    pub lock: Vec<String>,
    pub spec: Value,
}

impl Bank {
    pub fn len(&self) -> usize {
        self.order.len()
    }
    pub fn standard() -> R<Self> {
        let mut bank = Self::default();
        let defs: Vec<Value> =
            serde_json::from_str(include_str!("../std.json")).map_err(|_| (27, 0))?;
        for v in defs {
            bank.insert(v)?;
            bank.base += 1;
        }
        Ok(bank)
    }
    pub fn get(&self, id: &str) -> R<&Definition> {
        self.defs.get(id).map(Arc::as_ref).ok_or((28, 0))
    }
    fn resolve(&self, v: &Value, i: usize) -> R<String> {
        if let Some(s) = v.as_str()
            && self.defs.contains_key(s)
        {
            return Ok(s.to_string());
        }
        if let Some(k) = v.as_u64()
            && k < self.base as u64
        {
            return Ok(self.order[k as usize].clone());
        }
        Err((28, i))
    }
    fn imports(&self, v: &Value) -> R<Vec<String>> {
        let a = array(v, 0)?;
        if a.len() > 32 {
            return Err((4, 0));
        }
        let mut ids = vec![];
        for (i, x) in a.iter().enumerate() {
            let key = self.resolve(x, i)?;
            if ids.contains(&key) {
                return Err((28, i));
            }
            ids.push(key)
        }
        Ok(ids)
    }
    pub fn insert(&mut self, mut v: Value) -> R<String> {
        let [ver, args, out, effects, refs, body, cases] = array(&v, 0)? else {
            return Err((27, 0));
        };
        if ver != 1
            || !(1..=16).contains(&array(cases, 6)?.len())
            || array(body, 5)?.len() > 256
            || array(args, 1)?.len() > 16
        {
            return Err((27, 0));
        }
        let inputs = array(args, 1)?
            .iter()
            .map(|a| byte(a, 1))
            .collect::<R<Vec<_>>>()?;
        let output = byte(out, 2)?;
        let effects = byte(effects, 3)?;
        if !inputs.iter().all(|t| matches!(t, 1 | 2 | 4)) || !matches!(output, 1 | 4) || effects > 1
        {
            return Err((26, 0));
        }
        let deps = self.imports(refs)?;
        v[4] = json!(deps);
        let len = serde_json::to_vec(&v).unwrap().len();
        if len > 32768 {
            return Err((4, len));
        }
        let key = hash(&v);
        if self.defs.contains_key(&key) {
            return Ok(key);
        }
        if self.size + len > 4 << 20 || self.defs.len() >= 512 {
            return Err((4, self.defs.len()));
        }
        let f = Definition {
            inputs,
            output,
            effects,
            deps,
            data: v,
        };
        for (i, case) in array(&f.data[6], 6)?.iter().enumerate() {
            if !link::check_case(self, &f, case)? {
                return Err((30, i));
            }
        }
        self.size += len;
        self.order.push(key.clone());
        self.defs.insert(key.clone(), Arc::new(f));
        Ok(key)
    }
    pub fn inspect(&self, id: &Value) -> R<Value> {
        let key = self.resolve(id, 0)?;
        Ok(json!([18, key, self.get(&key)?.data]))
    }
    pub fn find(
        &self,
        inputs: &Value,
        out: &Value,
        mask: &Value,
        tests: Option<&Value>,
    ) -> R<Value> {
        let bits = byte(mask, 3)?;
        let cases = if let Some(t) = tests {
            array(t, 4)?
        } else {
            &[]
        };
        if cases.len() > 8
            || (tests.is_some()
                && (cases.is_empty()
                    || inputs.is_null()
                    || out.is_null()
                    || serde_json::to_vec(&cases).unwrap().len() > 8192))
        {
            return Err((27, 4));
        }
        let mut rows = vec![];
        for (i, key) in self.order.iter().enumerate() {
            let f = self.get(key)?;
            if (!inputs.is_null() && f.data[1] != *inputs)
                || (!out.is_null() && f.data[2] != *out)
                || f.effects & !bits != 0
            {
                continue;
            }
            if !cases
                .iter()
                .all(|c| matches!(link::check_case(self, f, c), Ok(true)))
            {
                continue;
            }
            rows.push(json!([
                if i < self.base { Some(i) } else { None },
                key,
                f.inputs,
                f.output,
                f.effects
            ]));
        }
        rows.sort_by(|a, b| a[1].as_str().cmp(&b[1].as_str()));
        Ok(json!([17, rows]))
    }
    fn visit(
        &self,
        keys: &[String],
        seen: &mut BTreeSet<String>,
        order: &mut Vec<String>,
    ) -> R<()> {
        for k in keys {
            if seen.insert(k.clone()) {
                self.visit(&self.get(k)?.deps, seen, order)?;
                order.push(k.clone())
            }
        }
        Ok(())
    }
    pub fn frontier(&self, job: &Value) -> R<Value> {
        let [v, eff, refs, body] = array(job, 0)? else {
            return Err((27, 0));
        };
        if v != 1 {
            return Err((27, 0));
        }
        link::next(self, byte(eff, 1)?, &self.imports(refs)?, array(body, 3)?)
    }
    pub fn product(&self, job: &Value) -> R<Product> {
        let [v, eff, refs, body] = array(job, 0)? else {
            return Err((27, 0));
        };
        if v != 1 || serde_json::to_vec(job).unwrap().len() > 1 << 20 {
            return Err((27, 0));
        }
        let effects = byte(eff, 1)?;
        let deps = self.imports(refs)?;
        let (src, plan) = link::link(self, effects, &deps, array(body, 3)?)?;
        let mut lock = vec![];
        self.visit(&deps, &mut BTreeSet::new(), &mut lock)?;
        Ok(Product {
            src,
            plan,
            lock,
            spec: json!([1, effects, deps, body]),
        })
    }
    fn entries(&self, keys: &[String]) -> Value {
        Value::Array(keys.iter().map(|k| json!([k, self.defs[k].data])).collect())
    }
    pub fn snapshot(&self) -> Value {
        self.entries(&self.order[self.base..])
    }
    pub fn restore(&mut self, a: &Value) -> R<()> {
        let entries = array(a, 0)?;
        if entries.len() > 512 {
            return Err((4, 0));
        }
        for (i, item) in entries.iter().enumerate() {
            let [key, def] = array(item, i)? else {
                return Err((27, i));
            };
            if def
                .get(4)
                .and_then(Value::as_array)
                .is_none_or(|v| v.iter().any(|k| !k.is_string()))
                || *key != hash(def)
                || *key != self.insert(def.clone())?
            {
                return Err((31, i));
            }
        }
        Ok(())
    }
    pub fn pack(&self, job: &Value) -> R<Value> {
        self.pack_plan(job).map(|(_, bundle)| bundle)
    }
    pub(super) fn pack_plan(&self, job: &Value) -> R<(Plan, Value)> {
        let p = self.product(job)?;
        let bundle = json!([1, p.spec, self.entries(&p.lock), p.src]);
        Ok((p.plan, json!([20, hash(&bundle), bundle])))
    }
    pub fn verify(&self, expected: &Value, bundle: &Value) -> R<(Self, Product)> {
        let [v, spec, entries, src] = array(bundle, 0)? else {
            return Err((27, 0));
        };
        if v != 1 || *expected != hash(bundle) {
            return Err((31, 0));
        }
        let mut isolated = Self::default();
        isolated.restore(entries)?;
        let p = isolated.product(spec)?;
        if isolated.entries(&p.lock) != *entries || p.spec != *spec || *src != json!(p.src) {
            return Err((31, 0));
        }
        let mut next = self.clone();
        for k in &p.lock {
            if !next.defs.contains_key(k) {
                next.insert(isolated.get(k)?.data.clone())?;
            }
        }
        Ok((next, p))
    }
}
