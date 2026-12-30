use super::{Op, Plan, project};

const ALL: u8 = 0b11111;
const ZERO: u16 = 0x000f;
const LAST: u16 = 0xf000;
const ODD: u16 = 0xf0f0;
const READ: u16 = 0x1111;

#[derive(Clone, Copy)]
struct Guard {
    needs: u8,
    cells: u16,
}

#[derive(Clone, Copy)]
enum Node {
    Literal(u64),
    Input(u8),
    Parity,
    Boolean(Guard),
    Revision(Guard),
    Unit(Guard),
}

use Node::*;

fn atom(needs: u8) -> Node {
    Boolean(Guard {
        needs,
        cells: u16::MAX,
    })
}

fn table(cells: u16) -> Node {
    Boolean(Guard { needs: 0, cells })
}

fn equal(a: Node, b: Node) -> Option<Node> {
    Some(match (a, b) {
        (Input(1), Input(4)) => atom(4),
        (Input(2), Input(5)) => atom(8),
        (Input(3), Input(6)) => atom(16),
        (Input(0), Literal(k @ 0..=2)) => table(READ << k),
        (Parity, Literal(0)) => table(!ODD),
        (Parity, Literal(1)) => table(ODD),
        _ => return None,
    })
}

fn join(op: u8, a: Node, b: Node) -> Option<Node> {
    Some(match (op, a, b) {
        (35, Input(1), Literal(1)) => atom(1),
        (35, Input(2), Literal(1)) => atom(2),
        (35, Input(3), Literal(1)) => table(!ZERO),
        (35, Input(0), Literal(1)) => table(!READ),
        (35, Literal(k), Input(3)) if k == u64::MAX - 1 => table(!LAST),
        (39, Input(3), Literal(2)) => Parity,
        (40, _, _) => return equal(a, b).or_else(|| equal(b, a)),
        (41, Boolean(x), Boolean(y)) => Boolean(Guard {
            needs: x.needs | y.needs,
            cells: x.cells & y.cells,
        }),
        (42, Boolean(x), Boolean(y)) if x.needs == y.needs => Boolean(Guard {
            needs: x.needs,
            cells: x.cells | y.cells,
        }),
        (45, Boolean(g), Input(3)) => Revision(g),
        (45, Boolean(g), Literal(1)) => Unit(g),
        _ => return None,
    })
}

fn total(x: Guard, y: Guard) -> bool {
    if x.needs != ALL || y.needs != ALL || y.cells & (!x.cells | LAST) != 0 {
        return false;
    }
    for (i, rev) in [0, 1, 2, u64::MAX].into_iter().enumerate() {
        for action in 0..4 {
            let bit = 1u16 << (4 * i + action);
            let base = if x.cells & bit != 0 { rev } else { 0 };
            let inc = u64::from(y.cells & bit != 0);
            let out = project([action as u64, 1, 1, rev, 1, 1, rev]);
            if base.checked_add(inc) != Some(out) {
                return false;
            }
        }
    }
    true
}

fn prove(code: &[Op]) -> Option<bool> {
    let (&Op(32, left, right), body) = code.split_last()? else {
        return None;
    };
    let mut nodes = [Literal(0); 64];
    if body.len() > nodes.len() {
        return None;
    }
    for (i, &Op(op, a, b)) in body.iter().enumerate() {
        let prior = &nodes[..i];
        nodes[i] = match op {
            1 => Literal(a),
            10 if a < 7 => Input(a as u8),
            _ => join(op, *prior.get(a as usize)?, *prior.get(b as usize)?)?,
        };
    }
    let prefix = &nodes[..body.len()];
    match (*prefix.get(left as usize)?, *prefix.get(right as usize)?) {
        (Revision(x), Unit(y)) | (Unit(y), Revision(x)) => Some(total(x, y)),
        _ => None,
    }
}

pub(super) fn accept(plan: &Plan) -> bool {
    plan.arity() == 7
        && plan.effects() == 0
        && plan.reads().is_empty()
        && matches!(plan.graph.roots.as_slice(), [[0, i, 0]] if i + 1 == plan.graph.code.len())
        && prove(&plan.graph.code) == Some(true)
}
