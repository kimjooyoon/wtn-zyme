use super::*;
use std::borrow::Cow;

pub(super) enum Program {
    Dag(Plan),
    Pass { roots: [u8; 5], test: u8, arg: u8 },
}

impl Program {
    pub(super) fn lower(plan: Plan, direct: bool) -> Self {
        if direct {
            let g = &plan.graph;
            let roots = std::array::from_fn(|i| g.roots[i][1] as u8);
            let Op(test, arg, _) = g.code[roots[0] as usize];
            Self::Pass {
                roots,
                test,
                arg: arg as u8,
            }
        } else {
            Self::Dag(plan)
        }
    }

    pub(super) fn direct(&self) -> bool {
        matches!(self, Self::Pass { .. })
    }

    pub(super) fn size(&self) -> (usize, usize) {
        match self {
            Self::Dag(plan) => (plan.graph.code.len(), plan.graph.roots.len()),
            Self::Pass { .. } => (5, 5),
        }
    }

    pub(super) fn expand(&self) -> R<Cow<'_, Plan>> {
        match self {
            Self::Dag(plan) => Ok(Cow::Borrowed(plan)),
            Self::Pass { roots, test, arg } => {
                let mut code = vec![Op(*test, *arg as u64, *arg as u32); 5];
                for (slot, &id) in roots[1..].iter().enumerate() {
                    code[id as usize] = Op(10, slot as u64, 0);
                }
                let links = roots
                    .iter()
                    .enumerate()
                    .map(|(i, &id)| [if i == 0 { 9 } else { 0 }, id as usize, 0])
                    .collect();
                Ok(Cow::Owned(Plan {
                    checked: vec![],
                    reads: vec![],
                    pool: vec![],
                    graph: crate::graph::Graph::checked(code, links, &[], &[])?,
                }))
            }
        }
    }
}
