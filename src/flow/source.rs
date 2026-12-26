use super::*;
use crate::graph::Graph;
use serde::de::{Deserialize, Deserializer, Error, SeqAccess, Visitor};

const MAX_LOCAL: usize = 64;
struct Node(Op);
type Job = (u8, u8, [u8; 0], Vec<Node>);
type Source = (u8, u8, Vec<u64>, u8, u8, Job);

struct ReadNode;
impl<'de> Visitor<'de> for ReadNode {
    type Value = Node;
    fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str("[op,a,b?]")
    }
    fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Node, A::Error> {
        let op = seq.next_element()?.ok_or_else(|| A::Error::custom("27"))?;
        let a = seq.next_element()?.ok_or_else(|| A::Error::custom("27"))?;
        let b = match op {
            1 | 10 | 48 | 54 => 0,
            32..=46 => seq.next_element()?.ok_or_else(|| A::Error::custom("27"))?,
            _ => return Err(A::Error::custom("27")),
        };
        if seq.next_element::<serde::de::IgnoredAny>()?.is_some() {
            return Err(A::Error::custom("27"));
        }
        Ok(Node(Op(op, a, b)))
    }
}

impl<'de> Deserialize<'de> for Node {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        d.deserialize_seq(ReadNode)
    }
}

fn schedule(
    id: usize,
    nodes: &[Node],
    map: &mut [u8; MAX_LOCAL],
    code: &mut Vec<Op>,
) -> Option<usize> {
    let Node(Op(op, a, b)) = *nodes.get(id)?;
    if map[id] != u8::MAX {
        return Some(map[id] as usize);
    }
    let word = match op {
        1 | 10 => Op(op, a, 0),
        32..=46 if a < id as u64 && (b as usize) < id => {
            let l = schedule(a as usize, nodes, map, code)?;
            let r = schedule(b as usize, nodes, map, code)?;
            if code[l].0 == 1 && code[r].0 == 1 && crate::signature(op)?[2] == 1 {
                return None;
            }
            Op(op, l as u64, r as u32)
        }
        _ => return None,
    };
    if code.contains(&word) {
        return None;
    }
    let dst = code.len();
    map[id] = dst as u8;
    code.push(word);
    Some(dst)
}

fn closed((v, effect, [], rows): Job) -> Option<Plan> {
    if v != 1 || effect != 0 || rows.len() > MAX_LOCAL {
        return None;
    }
    let split = rows.iter().position(|n| n.0.0 == 54)?;
    let (nodes, outputs) = rows.split_at(split);
    let mut map = [u8::MAX; MAX_LOCAL];
    let mut code = Vec::with_capacity(nodes.len());
    let mut roots = Vec::with_capacity(outputs.len());
    for Node(Op(op, a, _)) in outputs {
        let tag = match op {
            54 => 9,
            48 => 0,
            _ => return None,
        };
        roots.push([tag, schedule(*a as usize, nodes, &mut map, &mut code)?, 0]);
    }
    if code.len() != split {
        return None;
    }
    drop(rows);
    Some(Plan {
        checked: vec![],
        reads: vec![],
        pool: vec![],
        graph: Graph::checked(code, roots, &[], &[]).ok()?,
    })
}

impl Flow {
    pub(super) fn small_plan(job: &Value) -> Option<Plan> {
        if job.get(3)?.as_array()?.len() > MAX_LOCAL {
            return None;
        }
        closed(Job::deserialize(job).ok()?)
    }

    pub fn from_slice(bytes: &[u8]) -> R<Self> {
        if bytes.len() <= 4096
            && let Ok((1, width, seed, mask, view, job)) = serde_json::from_slice::<Source>(bytes)
            && Self::shape(width as usize, seed.len(), mask, view)
            && let Some(plan) = closed(job)
        {
            return Self::lower(width as usize, seed, mask, view, plan);
        }
        Self::compile(&serde_json::from_slice(bytes).map_err(|_| (13, 0))?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::Bank;

    fn image(f: Flow) -> R<Vec<u8>> {
        f.image(f.select())
    }

    fn compare(bank: &Bank, spec: &Value) {
        let expected = Flow::build(bank, spec).and_then(|(f, _)| image(f));
        let raw = serde_json::to_vec(spec).unwrap();
        assert_eq!(Flow::compile(spec).and_then(image), expected, "{spec}");
        assert_eq!(Flow::from_slice(&raw).and_then(image), expected, "{spec}");
    }

    #[test]
    fn closed_graph_source_images_and_rejections() {
        let bank = Bank::standard().unwrap();
        for src in [
            include_str!("../../streams/0.json"),
            include_str!("../../streams/1.json"),
            include_str!("../../streams/2.json"),
            include_str!("../../streams/3.json"),
            include_str!("../../streams/5.json"),
        ] {
            let spec: Value = serde_json::from_str(src).unwrap();
            assert!(Flow::small_plan(&spec[5]).is_some());
            compare(&bank, &spec);
            let mut padded = src.as_bytes().to_vec();
            padded.resize(4097, b' ');
            let expected = Flow::build(&bank, &spec).and_then(|(f, _)| image(f));
            assert_eq!(Flow::from_slice(&padded).and_then(image), expected);
            padded.push(b']');
            assert_eq!(Flow::from_slice(&padded).err(), Some((13, 0)));
            for i in 0..spec[5][3].as_array().unwrap().len() {
                let mut extra = spec.clone();
                extra[5][3][i].as_array_mut().unwrap().push(json!(0));
                compare(&bank, &extra);
                let mut missing = spec.clone();
                missing[5][3][i].as_array_mut().unwrap().pop();
                compare(&bank, &missing);
                for j in 0..spec[5][3][i].as_array().unwrap().len() {
                    for x in [
                        0,
                        1,
                        2,
                        3,
                        4,
                        5,
                        9,
                        10,
                        12,
                        16,
                        32,
                        35,
                        40,
                        45,
                        48,
                        54,
                        64,
                        255,
                        256,
                        u64::MAX,
                    ] {
                        let mut altered = spec.clone();
                        altered[5][3][i][j] = json!(x);
                        compare(&bank, &altered);
                    }
                }
            }
            for i in 0..6 {
                for x in [
                    json!(-1),
                    json!(0.0),
                    json!(1.0),
                    json!(false),
                    Value::Null,
                    json!([]),
                ] {
                    let mut altered = spec.clone();
                    altered[i] = x;
                    compare(&bank, &altered);
                }
            }
        }
    }

    #[test]
    fn packed_root_order_roundtrips_for_every_valid_test_location() {
        let mut total = 0;
        for test in [35, 40] {
            for n in 0..3125 {
                let slots: [usize; 5] = std::array::from_fn(|i| n / 5usize.pow(i as u32) % 5);
                if !(0..5).all(|j| slots.contains(&j)) {
                    continue;
                }
                for cond in 0..4 {
                    let arg = slots[cond + 1];
                    if arg >= slots[0] {
                        continue;
                    }
                    let mut code = vec![Op(test, arg as u64, arg as u32); 5];
                    let mut roots = vec![[9, slots[0], 0]];
                    for i in 0..4 {
                        code[slots[i + 1]] = Op(10, i as u64, 0);
                        roots.push([0, slots[i + 1], 0]);
                    }
                    let g = Graph::checked(code, roots, &[], &[]).unwrap();
                    let direct = g.export(&[], &[]);
                    let plan = Plan {
                        graph: g,
                        checked: vec![],
                        reads: vec![],
                        pool: vec![],
                    };
                    let flow = Flow::lower(4, vec![], 255, 0, plan).unwrap();
                    assert!(flow.program.direct());
                    assert_eq!(flow.program.expand().unwrap().graph(), direct);
                    let bytes = flow.image(7).unwrap();
                    let (again, v) = Flow::load(&bytes).unwrap();
                    assert_eq!(v, 7);
                    assert_eq!(again.image(v).unwrap(), bytes);
                    assert_eq!(again.program.expand().unwrap().graph(), direct);
                    total += 1;
                }
            }
        }
        assert_eq!(total, 480);
    }
}
