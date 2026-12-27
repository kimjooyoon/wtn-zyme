use super::{
    MAX_EVENTS, R, Value, draft, json, post,
    program::{self, Grant, MAX_FRAME},
    series,
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

fn sequence(start: u16, step: u16, modulus: u32, n: u32) -> R<Vec<u16>> {
    if step == 0 || !(1..=MAX_EVENTS as u32).contains(&n) {
        return Err((4, 0));
    }
    let first = u32::from(start);
    let delta = u32::from(step);
    if modulus == 0 {
        if first + (n - 1) * delta > 65535 {
            return Err((4, 0));
        }
        return Ok((0..n).map(|i| (first + i * delta) as u16).collect());
    }
    if modulus > 65536 || first.max(delta) >= modulus || n > modulus {
        return Err((4, 0));
    }
    Ok((0..n)
        .map(|i| ((first + i * delta) % modulus) as u16)
        .collect())
}

pub fn decode(frame: &[u8], modular: bool) -> R<(u16, Vec<u16>)> {
    if frame.len() > MAX_FRAME {
        return Err((4, 0));
    }
    fn canonical<T: Serialize>(frame: &[u8], data: &T) -> R<()> {
        if serde_json::to_vec(data).map_err(|_| (13, 0))? != frame {
            return Err((27, 0));
        }
        Ok(())
    }
    if let Ok(spec @ (who, start, step, n)) = serde_json::from_slice::<(u16, u16, u16, u32)>(frame)
    {
        canonical(frame, &spec)?;
        return Ok((who, sequence(start, step, 0, n)?));
    }
    if modular
        && let Ok(spec @ (who, start, step, m, n)) =
            serde_json::from_slice::<(u16, u16, u16, u32, u32)>(frame)
    {
        canonical(frame, &spec)?;
        if m == 0 {
            return Err((13, 0));
        }
        return Ok((who, sequence(start, step, m, n)?));
    }
    let spec: (u16, Vec<u16>) = serde_json::from_slice(frame).map_err(|_| (13, 0))?;
    if !(1..=MAX_EVENTS).contains(&spec.1.len()) {
        return Err((4, 0));
    }
    canonical(frame, &spec)?;
    Ok(spec)
}

fn factor(actor: u16, ids: &[u16]) -> R<Vec<u8>> {
    let bytes = match series::stride(ids) {
        Some((a, d, m)) if ids.len() >= 3 => {
            let n = ids.len() as u32;
            if !ids.iter().enumerate().all(|(i, &id)| {
                let value = u32::from(a) + i as u32 * u32::from(d);
                u32::from(id) == if m == 0 { value } else { value % m }
            }) {
                return Err((31, 0));
            }
            if m == 0 {
                serde_json::to_vec(&(actor, a, d, n))
            } else {
                serde_json::to_vec(&(actor, a, d, m, n))
            }
        }
        _ => serde_json::to_vec(&(actor, ids)),
    }
    .map_err(|_| (13, 0))?;
    if bytes.len() > MAX_FRAME {
        return Err((4, 0));
    }
    Ok(bytes)
}

fn unique(ids: &[u16]) -> R<(u16, u16)> {
    let mut seen = [0u64; 1024];
    let mut low = u16::MAX;
    let mut high = 0;
    for (i, &id) in ids.iter().enumerate() {
        let word = &mut seen[usize::from(id / 64)];
        let bit = 1u64 << (id % 64);
        if *word & bit != 0 {
            return Err((27, i));
        }
        *word |= bit;
        low = low.min(id);
        high = high.max(id);
    }
    Ok((low, high))
}

fn words(who: u16, ids: &[u16], total: u64, peak: u64) -> R<Grant> {
    let (lo, hi) = unique(ids)?;
    let n = ids.len() as u64;
    if !post::valid_claim([8, who.into(), lo.into(), peak])
        || !total.is_multiple_of(4)
        || total < peak + 8 * (n - 1)
        || total > peak * n
    {
        return Err((27, 5));
    }
    Ok([
        259,
        who.into(),
        who.into(),
        lo.into(),
        hi.into(),
        0,
        0,
        total,
        peak,
        n,
    ])
}

fn bind(pin: &[u8; 32], frame: &[u8], terms: &[u8; 32], need: &Grant) -> [u8; 32] {
    let mut h = post::Binding::new(86, pin, &(frame.len() as u32).to_le_bytes());
    h.extend(frame);
    h.extend(terms);
    for word in need {
        h.extend(&word.to_le_bytes());
    }
    h.finish()
}

pub struct Bound {
    frame: Vec<u8>,
    tag: [u8; 32],
    terms: [u8; 32],
    need: Grant,
    pin: [u8; 32],
}

impl Bound {
    pub fn draft(self) -> R<Value> {
        let selector: Value = serde_json::from_slice(&self.frame).map_err(|_| (13, 0))?;
        Ok(json!([
            64,
            84,
            [86, 3, hex::encode(self.pin), hex::encode(self.tag)],
            selector,
            hex::encode(self.terms),
            self.need
        ]))
    }

    pub fn authorize(&self, frame: &[u8], tag: &[u8; 32], grant: &Grant) -> R<()> {
        if self.frame != frame || &self.tag != tag {
            return Err((31, 0));
        }
        if !program::covers_claims(self.need, grant) {
            return Err((18, 0));
        }
        Ok(())
    }
}

pub fn compile(pin: [u8; 32], actor: u16, pairs: &[(u16, u32)]) -> R<Bound> {
    if !(1..=MAX_EVENTS).contains(&pairs.len()) {
        return Err((4, 4));
    }
    let mut digest = Sha256::new();
    let mut ids = Vec::with_capacity(pairs.len());
    let mut total = 0;
    let mut peak = 0;
    for (i, &(id, bond)) in pairs.iter().enumerate() {
        let amount = u64::from(bond);
        if !post::valid_claim([8, actor.into(), id.into(), amount]) {
            return Err((27, i));
        }
        total += amount;
        peak = peak.max(amount);
        ids.push(id);
        digest.update(id.to_le_bytes());
        digest.update(bond.to_le_bytes());
    }
    let terms = digest.finalize().into();
    let need = words(actor, &ids, total, peak)?;
    let frame = factor(actor, &ids)?;
    let tag = bind(&pin, &frame, &terms, &need);
    Ok(Bound {
        frame,
        tag,
        terms,
        need,
        pin,
    })
}

pub(super) fn plan(rev: &Value, who: &Value, pairs: &Value) -> R<Value> {
    compile(
        post::revision(rev)?,
        u16::deserialize(who).map_err(|_| (27, 3))?,
        &draft::terms(pairs)?,
    )?
    .draft()
}

pub const MAX_DRAFT: usize = MAX_FRAME + 512;

pub fn approved_frame(
    bytes: &[u8],
    expected: &[u8; 32],
    tag: &[u8; 32],
    grant: &Grant,
) -> R<Vec<u8>> {
    if bytes.len() > MAX_DRAFT {
        return Err((4, 0));
    }
    let draft: Value = serde_json::from_slice(bytes).map_err(|_| (13, 0))?;
    if serde_json::to_vec(&draft).map_err(|_| (13, 0))? != bytes {
        return Err((27, 0));
    }
    if post::revision(&draft[2][2])? != *expected {
        return Err((19, 0));
    }
    Ok(verify(&draft, &Value::String(hex::encode(tag)), grant)?.0)
}

pub(crate) fn prepare(draft: &Value, approved: &Value, grant: &Value) -> R<Value> {
    let grant = Grant::deserialize(grant).map_err(|_| (27, 4))?;
    let (frame, cost) = verify(draft, approved, &grant)?;
    let body = String::from_utf8(frame).map_err(|_| (13, 0))?;
    Ok(json!([64, draft[2], cost, body]))
}

fn verify(draft: &Value, approved: &Value, grant: &Grant) -> R<(Vec<u8>, [u64; 5])> {
    let Some([op, mode, header, selector, digest, scope]) = draft.as_array().map(Vec::as_slice)
    else {
        return Err((27, 2));
    };
    if op != 64 || mode != 84 || &header[3] != approved {
        return Err((31, 2));
    }
    let need = Grant::deserialize(scope).map_err(|_| (27, 5))?;
    let pin = post::revision(&header[2])?;
    let terms = post::revision(digest)?;
    let frame = serde_json::to_vec(selector).map_err(|_| (13, 0))?;
    let (actor, ids) = decode(&frame, true)?;
    if words(actor, &ids, need[7], need[8])? != need || factor(actor, &ids)? != frame {
        return Err((31, 3));
    }
    let tag = bind(&pin, &frame, &terms, &need);
    if *header != json!([86, 3, header[2], hex::encode(tag)]) {
        return Err((31, 2));
    }
    if !program::covers_claims(need, grant) {
        return Err((18, 4));
    }
    let digits = |x: u16| u64::from(x.max(1).ilog10() + 1);
    let width = 10 + digits(actor);
    let len = ids.iter().map(|&id| width + digits(id)).sum::<u64>();
    Ok((frame, [need[9], need[7], 1, len, len + width]))
}
