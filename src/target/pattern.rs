use super::{key, lower};
use crate::{R, agent::Reply, library::array};
use serde_json::{Value, json};

mod replay;
pub(crate) use replay::pack;

const EVENTS: usize = 1 << 40;
const BYTES: usize = (1 << 52) - 1;
const MATERIAL: usize = 1 << 20;

enum Form {
    Block(Vec<u8>, Vec<[usize; 3]>),
    Pair(usize, usize),
    Repeat(usize),
    Slice(usize, usize, usize),
}

struct Node {
    events: usize,
    size: usize,
    form: Form,
}

struct Position {
    leaf: usize,
    node: usize,
    start: usize,
    width: usize,
    offset: usize,
}

pub(crate) struct Pattern {
    nodes: Vec<Node>,
    pin: String,
}

fn number(v: &Value, i: usize) -> R<usize> {
    v.as_u64()
        .and_then(|n| usize::try_from(n).ok())
        .ok_or((27, i))
}

impl Pattern {
    pub(crate) fn example() -> Value {
        json!([
            [0, [2, [[1, 1], [1, 0], [5, 1, [0, 1]]]], [[97], 17]],
            [2, 0, 1000000]
        ])
    }

    pub(crate) fn compile(graph: &Value, pin: Option<&Value>) -> R<Self> {
        Self::admit(graph, pin)?.ok_or((4, 0))
    }

    fn admit(graph: &Value, pin: Option<&Value>) -> R<Option<Self>> {
        let rows = array(graph, 0)?;
        if !(1..=64).contains(&rows.len()) {
            return Err((4, rows.len()));
        }
        let source = serde_json::to_vec(&(58u8, graph)).unwrap();
        if source.len() > MATERIAL {
            return Ok(None);
        }
        let digest = key(&source);
        if pin.is_some_and(|p| p != &digest) {
            return Err((31, 0));
        }
        let mut plan = Self {
            nodes: Vec::with_capacity(rows.len()),
            pin: digest,
        };
        let mut live = [false; 64];
        let mut left = MATERIAL;
        let mut terms = 4096usize;
        for (i, row) in rows.iter().enumerate() {
            let mut prior = |v: &Value| -> R<usize> {
                let j = number(v, i)?;
                if j >= i {
                    return Err((23, i));
                }
                live[j] = true;
                Ok(j)
            };
            let node = match array(row, i)? {
                [op, src, args] if op == 0 => {
                    if src.get(0).is_none_or(|v| v != 2) {
                        return Err((27, i));
                    }
                    terms = terms.checked_sub(array(&src[1], i)?.len()).ok_or((4, i))?;
                    let local = Value::String(key(&serde_json::to_vec(src).unwrap()));
                    let Reply::Events(bytes, map) = lower(src, Some((&local, args)))? else {
                        return Err((27, i));
                    };
                    if map.is_empty() {
                        return Err((23, i));
                    }
                    left = left.checked_sub(bytes.len()).ok_or((4, i))?;
                    Node {
                        events: map.len(),
                        size: bytes.len(),
                        form: Form::Block(bytes, map),
                    }
                }
                [op, x, y] if op == 1 => {
                    let (a, b) = (prior(x)?, prior(y)?);
                    let (l, r) = (&plan.nodes[a], &plan.nodes[b]);
                    Node {
                        events: l.events + r.events,
                        size: l.size + r.size,
                        form: Form::Pair(a, b),
                    }
                }
                [op, x, n] if op == 2 => {
                    let a = prior(x)?;
                    let k = number(n, i)?;
                    let l = &plan.nodes[a];
                    if k == 0 || k > EVENTS / l.events || k > BYTES / l.size {
                        return Err((4, i));
                    }
                    Node {
                        events: l.events * k,
                        size: l.size * k,
                        form: Form::Repeat(a),
                    }
                }
                [op, x, start, count] if op == 3 => {
                    let a = prior(x)?;
                    let (first, n) = (number(start, i)?, number(count, i)?);
                    let l = &plan.nodes[a];
                    if first >= l.events || n == 0 || n > l.events - first {
                        return Err((25, i));
                    }
                    let from = plan.start(a, first);
                    let to = plan.start(a, first + n);
                    Node {
                        events: n,
                        size: to - from,
                        form: Form::Slice(a, first, from),
                    }
                }
                _ => return Err((27, i)),
            };
            if node.events > EVENTS || node.size > BYTES {
                return Err((4, i));
            }
            plan.nodes.push(node);
        }
        if let Some(i) = live[..rows.len() - 1].iter().position(|v| !*v) {
            return Err((23, i));
        }
        Ok(Some(plan))
    }

    pub(crate) fn summary(&self) -> Value {
        let root = self.nodes.last().unwrap();
        json!([58, root.events, root.size, self.pin])
    }

    fn start(&self, id: usize, event: usize) -> usize {
        if self.nodes[id].events == event {
            self.nodes[id].size
        } else {
            self.locate(id, event).start
        }
    }

    fn locate(&self, id: usize, event: usize) -> Position {
        match &self.nodes[id].form {
            Form::Block(_, map) => {
                let [node, start, width] = map[event];
                Position {
                    leaf: id,
                    node,
                    start,
                    width,
                    offset: start,
                }
            }
            Form::Pair(a, b) => {
                let left = &self.nodes[*a];
                if event < left.events {
                    return self.locate(*a, event);
                }
                let mut p = self.locate(*b, event - left.events);
                p.start += left.size;
                p
            }
            Form::Repeat(a) => {
                let child = &self.nodes[*a];
                let mut p = self.locate(*a, event % child.events);
                p.start += (event / child.events) * child.size;
                p
            }
            Form::Slice(a, first, from) => {
                let mut p = self.locate(*a, first + event);
                p.start -= from;
                p
            }
        }
    }

    fn copy(&self, id: usize, at: usize, n: usize, out: &mut Vec<u8>) {
        if n == 0 {
            return;
        }
        match &self.nodes[id].form {
            Form::Block(data, _) => out.extend_from_slice(&data[at..at + n]),
            Form::Pair(a, b) => {
                let width = self.nodes[*a].size;
                let left = n.min(width.saturating_sub(at));
                self.copy(*a, at, left, out);
                self.copy(*b, at.saturating_sub(width), n - left, out);
            }
            Form::Repeat(a) => {
                let width = self.nodes[*a].size;
                let start = out.len();
                let pos = at % width;
                let head = n.min(width - pos);
                self.copy(*a, pos, head, out);
                self.copy(*a, 0, n.min(width) - head, out);
                while out.len() - start < n {
                    let done = out.len() - start;
                    out.extend_from_within(start..start + done.min(n - done));
                }
            }
            Form::Slice(a, _, from) => self.copy(*a, at + from, n, out),
        }
    }

    pub(crate) fn read(&self, q: &Value, cap: usize) -> R<Reply> {
        let root = self.nodes.len() - 1;
        let top = &self.nodes[root];
        let args = array(q, 0)?;
        match args {
            [op, v] | [op, v, _, _] if op == 0 => {
                let i = number(v, 1)?;
                if i >= top.events {
                    return Err((25, 1));
                }
                let p = self.locate(root, i);
                let (skip, len) = if args.len() == 4 {
                    (number(&args[2], 2)?, number(&args[3], 3)?)
                } else {
                    (0, 16)
                };
                if skip >= p.width || len == 0 || len > cap.min(512) {
                    return Err((4, 2));
                }
                let Form::Block(data, _) = &self.nodes[p.leaf].form else {
                    return Err((27, 0));
                };
                let part = &data[p.offset + skip..p.offset + p.width.min(skip + len)];
                Ok(Reply::Json(json!([
                    58,
                    [i, p.start, p.width, p.leaf, p.node],
                    skip,
                    part
                ])))
            }
            [op, off, len] if op == 1 => {
                let (at, n) = (number(off, 1)?, number(len, 2)?);
                if at >= top.size || n == 0 || n > cap {
                    return Err((4, 1));
                }
                let n = n.min(top.size - at);
                let mut out = Vec::with_capacity(n);
                self.copy(root, at, n, &mut out);
                Ok(Reply::Window(at, out))
            }
            [op, id] if op == 2 => {
                let i = number(id, 1)?;
                let node = self.nodes.get(i).ok_or((23, 1))?;
                let edge = match &node.form {
                    Form::Block(_, _) => json!([0]),
                    Form::Pair(a, b) => json!([1, a, b]),
                    Form::Repeat(a) => json!([2, a, node.events / self.nodes[*a].events]),
                    Form::Slice(a, first, _) => json!([3, a, first, node.events]),
                };
                Ok(Reply::Json(json!([58, i, node.events, node.size, edge])))
            }
            _ => Err((27, 0)),
        }
    }
}
