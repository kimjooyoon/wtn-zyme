use super::{Form, MATERIAL, Pattern, R, Reply, Value, json, key, lower};
use sha2::{Digest, Sha256};

struct Basis<'a> {
    body: &'a [Value],
    args: &'a [Value],
    active: Vec<bool>,
    dest: Vec<usize>,
    scan: usize,
    param: usize,
}

fn refs(node: &Value) -> &[Value] {
    let row = node.as_array().unwrap();
    match row[0].as_u64().unwrap() {
        2 | 3 => &row[1..],
        4 | 5 => row[2].as_array().unwrap(),
        _ => &[],
    }
}

impl<'a> Basis<'a> {
    fn new(leaf: &'a Value) -> Self {
        let body = leaf[1][1].as_array().unwrap();
        Self {
            body,
            args: leaf[2].as_array().unwrap(),
            active: vec![false; body.len()],
            dest: vec![usize::MAX; body.len()],
            scan: 0,
            param: 0,
        }
    }

    fn close(&mut self) -> usize {
        let mut n = 0;
        for i in (0..self.body.len()).rev() {
            if self.active[i] {
                n += usize::from(self.body[i][0] != 5);
                for edge in refs(&self.body[i]) {
                    self.active[edge.as_u64().unwrap() as usize] = true
                }
            }
        }
        n
    }

    fn remap(&self, i: usize) -> R<Value> {
        let node = &self.body[i];
        let map = |v: &Value| {
            let dst = self.dest[v.as_u64().unwrap() as usize];
            if dst == usize::MAX {
                Err((23, i))
            } else {
                Ok(dst)
            }
        };
        Ok(match node[0].as_u64().unwrap() {
            2 | 3 => json!([node[0], map(&node[1])?]),
            4 | 5 => json!([
                node[0],
                node[1],
                refs(node).iter().map(map).collect::<R<Vec<_>>>()?
            ]),
            _ => node.clone(),
        })
    }

    fn emit(&mut self, event: usize, nodes: &mut Vec<Value>, params: &mut Vec<Value>) -> R<usize> {
        while self.scan < event {
            let i = self.scan;
            self.scan += 1;
            let op = &self.body[i][0];
            if op == 1 {
                if self.active[i] {
                    params.push(self.args[self.param].clone())
                }
                self.param += 1;
            }
            if self.active[i] && op != 5 {
                self.dest[i] = nodes.len();
                nodes.push(self.remap(i)?)
            }
        }
        let at = nodes.len();
        nodes.push(self.remap(event)?);
        Ok(at)
    }
}

struct Expansion {
    source: Value,
    key: Value,
    params: Value,
    output: Reply,
}

fn same(left: &Reply, right: &Reply) -> bool {
    matches!((left,right),(Reply::Events(a,b),Reply::Events(c,d)) if a==c && b==d)
}

impl Pattern {
    fn expand(&self, graph: &Value, expected: Option<&Value>) -> R<Expansion> {
        let root = self.nodes.len() - 1;
        let top = &self.nodes[root];
        if top.events > 4096 || top.size > MATERIAL {
            return Err((4, root));
        }
        let mut sources: Vec<_> = self
            .nodes
            .iter()
            .enumerate()
            .map(|(i, node)| matches!(node.form, Form::Block(..)).then(|| Basis::new(&graph[i])))
            .collect();
        let mut events = Vec::with_capacity(top.events);
        for i in 0..top.events {
            let p = self.locate(root, i);
            sources[p.leaf].as_mut().unwrap().active[p.node] = true;
            events.push(p)
        }
        let len = top.events
            + sources
                .iter_mut()
                .flatten()
                .map(Basis::close)
                .sum::<usize>();
        if len > 4096 {
            return Err((4, len));
        }
        let mut nodes = Vec::with_capacity(len);
        let mut params = vec![];
        let mut offsets = Vec::with_capacity(top.events);
        for p in events {
            let id = sources[p.leaf]
                .as_mut()
                .unwrap()
                .emit(p.node, &mut nodes, &mut params)?;
            offsets.push([id, p.start, p.width])
        }
        let source = Value::Array(vec![2.into(), Value::Array(nodes)]);
        let params = Value::Array(params);
        let pin = Value::String(key(&serde_json::to_vec(&source).unwrap()));
        if expected.is_some_and(|k| k != &pin) {
            return Err((31, 0));
        }
        let output = lower(&source, Some((&pin, &params)))?;
        let mut bytes = Vec::with_capacity(top.size);
        self.copy(root, 0, top.size, &mut bytes);
        if !same(&output, &Reply::Events(bytes, offsets)) {
            return Err((31, root));
        }
        Ok(Expansion {
            source,
            key: pin,
            params,
            output,
        })
    }

    fn repeated_tail(&self, graph: &Value, expected: &Value) -> R<Option<Reply>> {
        let top = self.nodes.last().unwrap();
        let Form::Block(_, map) = &self.nodes[0].form else {
            return Ok(None);
        };
        let first = match self.nodes.as_slice() {
            [_, a] if matches!(a.form, Form::Repeat(0)) => 0,
            [_, a, b, c]
                if matches!(b.form, Form::Repeat(1)) && matches!(c.form, Form::Pair(0, 2)) =>
            {
                let Form::Slice(0, start, _) = a.form else {
                    return Ok(None);
                };
                if start + a.events != map.len() {
                    return Ok(None);
                }
                start
            }
            _ => return Ok(None),
        };
        let src = &graph[0][1];
        let body = src[1].as_array().unwrap();
        let unit = &map[first..];
        let base = unit[0][0];
        if base + unit.len() != body.len() {
            return Ok(None);
        }
        let extra = top.events - map.len();
        let count = body.len() + extra;
        if count > 4096 || top.size > MATERIAL {
            return Err((4, count));
        }
        let mut head = serde_json::to_vec(src).unwrap();
        head.truncate(head.len() - 2);
        let mut tail = serde_json::to_vec(&body[base..]).unwrap();
        tail.pop();
        tail[0] = b',';
        let n = extra / unit.len();
        if head.len() + n * tail.len() + 2 > MATERIAL {
            return Err((4, count));
        }
        let parts = std::iter::once(head.as_slice())
            .chain(std::iter::repeat_n(tail.as_slice(), n))
            .chain([b"]]".as_slice()]);
        if expected != &super::super::key_parts(parts) {
            return Err((31, 0));
        }
        let mut offsets = Vec::with_capacity(top.events);
        offsets.extend_from_slice(map);
        let width = self.nodes[0].size - unit[0][1];
        for k in 1..=n {
            for &[node, at, len] in unit {
                offsets.push([node + k * unit.len(), at + k * width, len])
            }
        }
        let mut bytes = Vec::with_capacity(top.size);
        self.copy(self.nodes.len() - 1, 0, top.size, &mut bytes);
        Ok(Some(Reply::Events(bytes, offsets)))
    }

    fn exact(&self, graph: &Value, expected: &Value) -> R<Reply> {
        if let Some(result) = self.repeated_tail(graph, expected)? {
            return Ok(result);
        }
        Ok(self.expand(graph, Some(expected))?.output)
    }

    pub(crate) fn replay(graph: &Value, pin: &Value, expected: &Value) -> R<Reply> {
        Self::compile(graph, Some(pin))?.exact(graph, expected)
    }
}

fn factor(src: &Value, args: &Value) -> Option<Value> {
    if src[0] != 2 {
        return None;
    }
    let body = src[1].as_array()?;
    let suffix = body.iter().rev().take_while(|n| n[0] == 5).count();
    if suffix < 2 {
        return None;
    }
    let last = |i: usize| &body[body.len() - i - 1];
    let mut prefix = vec![0usize; suffix];
    let (mut saved, mut width) = (0, 0);
    for i in 1..suffix {
        let mut j = prefix[i - 1];
        while j > 0 && last(i) != last(j) {
            j = prefix[j - 1]
        }
        j += usize::from(last(i) == last(j));
        prefix[i] = j;
        let step = i + 1 - j;
        if j > saved && (i + 1).is_multiple_of(step) {
            saved = j;
            width = step
        }
    }
    if saved == 0 {
        return None;
    }
    let once = &body[..body.len() - saved];
    let first = once.iter().filter(|n| n[0] == 5).count() - width;
    let more = saved / width;
    let leaf = json!([0, [2, once], args]);
    Some(if first == 0 {
        json!([leaf, [2, 0, more + 1]])
    } else {
        json!([leaf, [3, 0, first, width], [2, 1, more], [1, 0, 2]])
    })
}

fn size<T: serde::Serialize>(value: &T) -> usize {
    serde_json::to_vec(value).unwrap().len()
}

pub(crate) fn pack(args: &[Value]) -> R<Value> {
    let (flat, pattern) = match args {
        [graph] => {
            let plan = Pattern::compile(graph, None)?;
            let flat = plan.expand(graph, None)?;
            if let Some(check) = plan.repeated_tail(graph, &flat.key)?
                && !same(&flat.output, &check)
            {
                return Err((31, 0));
            }
            let request = json!([58, plan.pin, graph, [3, flat.key]]);
            (flat, Some(request))
        }
        [src, params] => {
            let pin = Value::String(key(&serde_json::to_vec(src).unwrap()));
            let output = lower(src, Some((&pin, params)))?;
            let flat = Expansion {
                source: src.clone(),
                key: pin,
                params: params.clone(),
                output,
            };
            let candidate = if let Some(graph) = factor(src, params)
                && size(&graph) <= MATERIAL
            {
                let plan = Pattern::compile(&graph, None)?;
                let check = plan.exact(&graph, &flat.key)?;
                if !same(&flat.output, &check) {
                    return Err((31, 0));
                }
                Some(json!([58, plan.pin, graph, [3, flat.key]]))
            } else {
                None
            };
            (flat, candidate)
        }
        _ => return Err((27, 0)),
    };
    let digest = hex::encode(Sha256::digest(serde_json::to_vec(&flat.output).unwrap()));
    let base = Value::Array(vec![46.into(), flat.key.clone(), flat.source, flat.params]);
    let before = size(&base);
    let (selected, after) = pattern
        .map(|req| {
            let length = size(&req);
            (req, length)
        })
        .filter(|(_, length)| *length < before)
        .unwrap_or((base, before));
    Ok(Value::Array(vec![
        61.into(),
        selected,
        json!([before, after]),
        flat.key,
        digest.into(),
    ]))
}
