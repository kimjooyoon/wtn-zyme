use super::*;
use crate::graph::Graph;
use sha2::{Digest, Sha256};

impl Flow {
    pub fn image(&self, variant: u8) -> R<Vec<u8>> {
        if !self.strategies().contains(&variant) {
            return Err((26, variant as usize));
        }
        let g = &self.plan.graph;
        let n = u16::try_from(g.code.len()).map_err(|_| (4, g.code.len()))?;
        let mut buf = vec![
            1,
            self.width as u8,
            self.mask,
            self.view,
            variant,
            self.seed.len() as u8,
            g.roots.len() as u8,
        ];
        buf.extend(n.to_le_bytes());
        for x in &self.seed {
            buf.extend(x.to_le_bytes());
        }
        for &Op(op, a, b) in &g.code {
            buf.push(op);
            buf.extend(a.to_le_bytes());
            buf.extend(u64::from(b).to_le_bytes());
        }
        for &[tag, i, _] in &g.roots {
            buf.push(tag as u8);
            buf.extend((i as u16).to_le_bytes());
        }
        buf.extend(Sha256::digest(&buf));
        Ok(buf)
    }
    pub fn load(buf: &[u8]) -> R<(Self, u8)> {
        let [
            1,
            width,
            mask,
            view,
            variant,
            seed_count,
            root_count,
            lo,
            hi,
            ..,
        ] = *buf
        else {
            return Err((27, 0));
        };
        let n = u16::from_le_bytes([lo, hi]) as usize;
        let seeds = seed_count as usize;
        let m = root_count as usize;
        let size = 9 + 8 * seeds + 17 * n + 3 * m;
        if !(1..=64).contains(&width)
            || seeds > 64
            || !(1..=129).contains(&m)
            || view > 3
            || (mask == 0 && view % 2 == 1)
            || n == 0
            || buf.len() != size + 32
        {
            return Err((27, 0));
        }
        if Sha256::digest(&buf[..size])[..] != buf[size..] {
            return Err((31, 0));
        }
        let (seed, data) = buf[9..size].split_at(8 * seeds);
        let seed = seed
            .as_chunks::<8>()
            .0
            .iter()
            .map(|&a| u64::from_le_bytes(a))
            .collect();
        let (nodes, links) = data.split_at(17 * n);
        let code = nodes
            .as_chunks::<17>()
            .0
            .iter()
            .enumerate()
            .map(|(i, r)| {
                Ok(Op(
                    r[0],
                    u64::from_le_bytes(r[1..9].try_into().unwrap()),
                    u32::try_from(u64::from_le_bytes(r[9..].try_into().unwrap()))
                        .map_err(|_| (23, i))?,
                ))
            })
            .collect::<R<Vec<_>>>()?;
        let roots = links
            .as_chunks::<3>()
            .0
            .iter()
            .map(|&[tag, a, b]| [tag as usize, u16::from_le_bytes([a, b]) as usize, 0])
            .collect();
        let plan = Plan {
            checked: vec![],
            reads: vec![],
            pool: vec![],
            graph: Graph::checked(code, roots, &[], &[])?,
        };
        let f = Self::lower(width as usize, seed, mask, view, plan)?;
        if !f.strategies().contains(&variant) {
            return Err((26, variant as usize));
        }
        Ok((f, variant))
    }
    pub(crate) fn emit_image(bank: &Bank, spec: &Value, id: &Value) -> R<Value> {
        let (f, pack) = Self::build(bank, spec)?;
        let variant = byte(id, 2)?;
        let image = f.image(variant)?;
        let (r, v) = Self::load(&image)?;
        if v != variant
            || r.plan.graph() != f.plan.graph()
            || r.seed != f.seed
            || r.mask != f.mask
            || r.view != f.view
            || r.width != f.width
        {
            return Err((31, 0));
        }
        Ok(json!([50, hash(&pack), variant, image]))
    }
}
