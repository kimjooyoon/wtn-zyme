use serde_json::Value;
use std::collections::BTreeSet;
use wtn_zyme::Fault;

pub const POLICY: &[u8] = include_bytes!("../../../received.span.json");
const MISMATCH: Fault = (31, 5);
const INVALID: Fault = (26, 0);

pub struct Anchor {
    n: usize,
    body: Vec<u8>,
}

fn digest(s: &str) -> Result<[u8; 32], Fault> {
    if s.len() != 64 || !s.is_ascii() {
        return Err(INVALID);
    }
    let mut bytes = [0; 32];
    for (i, b) in bytes.iter_mut().enumerate() {
        *b = u8::from_str_radix(&s[2 * i..2 * i + 2], 16).map_err(|_| INVALID)?;
    }
    Ok(bytes)
}

impl Anchor {
    pub fn save(args: &Value) -> Result<Self, Fault> {
        let p = &args["purchase"];
        if args.as_object().is_none_or(|m| m.len() != 2)
            || p.as_object().is_none_or(|m| m.len() != 4)
        {
            return Err(INVALID);
        }
        let ids = args["ids"].as_array().ok_or(INVALID)?;
        let terms = p["offers"].as_array().ok_or(INVALID)?;
        if p["v"] != 1 || !(1..=128).contains(&ids.len()) || !(1..=256).contains(&terms.len()) {
            return Err((4, 0));
        }
        let free = p["free"].as_u64().ok_or(INVALID)?;
        let mut base = format!("wtn quote v2\n{free}");
        let mut keys = BTreeSet::new();
        let mut prefix = 0;
        let mut len = 0;
        for (i, row) in terms.iter().enumerate() {
            let text = row.as_str().ok_or((26, i))?;
            if text.is_empty() || text.contains(['\0', '\r', '\n']) || text.len() >= 65535 - len {
                return Err((26, i));
            }
            if !text.starts_with('#') {
                let (key, tail) = text
                    .strip_prefix("offer ")
                    .and_then(|s| s.split_once(' '))
                    .ok_or((26, i))?;
                if keys.is_empty() {
                    prefix = len;
                }
                if !tail.is_ascii()
                    || lines::events::name(key, 500).is_err()
                    || ids.get(keys.len()).and_then(Value::as_str) != Some(key)
                    || !keys.insert(key)
                {
                    return Err((26, i));
                }
            }
            base.push('\n');
            base.push_str(text);
            len += text.len() + 1;
        }
        let hash = deals::hash(base.as_bytes());
        if keys.len() != ids.len() || p["quote_id"] != hash {
            return Err(MISMATCH);
        }
        let key = ids[0].as_str().ok_or(INVALID)?;
        let mut body = digest(&hash)?.to_vec();
        body.extend(free.to_le_bytes());
        body.extend((prefix as u16).to_le_bytes());
        body.extend((len as u16).to_le_bytes());
        body.extend(1u16.to_le_bytes());
        let tag = key.len() as u16 | (u16::from(!key.is_ascii()) << 15);
        body.extend(tag.to_le_bytes());
        body.extend(key.as_bytes());
        Ok(Self { n: ids.len(), body })
    }

    pub fn follow(
        &self,
        versions: [[u8; 32]; 2],
        action: u8,
        first: u64,
        mode: u8,
    ) -> Result<Vec<u8>, Fault> {
        if !(1..1 << 53).contains(&first)
            || action > 1
            || mode > 2
            || (mode != 0 && self.n as u64 + 2 > (1u64 << 53) - first)
        {
            return Err(INVALID);
        }
        let mut packet = Vec::with_capacity(152);
        packet.extend(148u32.to_le_bytes());
        packet.extend([0x93, 3, 24, 0xc6]);
        packet.extend(140u32.to_be_bytes());
        packet.extend(digest(&deals::hash(include_bytes!(
            "../../../received.follow.json"
        )))?);
        for pin in versions {
            packet.extend(pin);
        }
        packet.extend((self.n as u16).to_le_bytes());
        packet.push(action);
        packet.extend(first.to_le_bytes());
        packet.push(mode);
        packet.extend(&self.body[..32]);
        Ok(packet)
    }

    pub fn sequence(
        &self,
        versions: [[u8; 32]; 2],
        first: u64,
        mode: u8,
        slots: &[u8],
        [extra, action]: [u8; 2],
    ) -> Result<Vec<u8>, Fault> {
        if extra == 0 {
            return Err((4, 0));
        }
        if action > 1 {
            return Err(INVALID);
        }
        let mut packet = self.frame(versions, first, mode, slots)?;
        packet.splice(110..110, [extra, action]);
        let len = packet.len() as u32;
        packet[..4].copy_from_slice(&(len - 4).to_le_bytes());
        packet[6] = 25;
        packet[8..12].copy_from_slice(&(len - 12).to_be_bytes());
        packet[12..44].copy_from_slice(&digest(&deals::hash(include_bytes!(
            "../../../received.sequence.json"
        )))?);
        Ok(packet)
    }

    pub fn frame(
        &self,
        versions: [[u8; 32]; 2],
        first: u64,
        mode: u8,
        slots: &[u8],
    ) -> Result<Vec<u8>, Fault> {
        if !(1..1 << 53).contains(&first)
            || mode > 2
            || (mode != 0 && self.n as u64 + 2 > (1u64 << 53) - first)
        {
            return Err(INVALID);
        }
        if !slots.is_empty() && slots.len() != self.n {
            return Err((27, self.n));
        }
        let mut seen = [false; 128];
        for (i, &id) in slots.iter().enumerate() {
            let k = usize::from(id);
            if k >= self.n || seen[k] {
                return Err((26, i));
            }
            seen[k] = true;
        }
        let mut data = Vec::with_capacity(119 + self.body.len() + slots.len());
        data.extend([0; 12]);
        data.extend(digest(&deals::hash(POLICY))?);
        for pin in versions {
            data.extend(pin);
        }
        data.extend((self.n as u16).to_le_bytes());
        data.extend(first.to_le_bytes());
        data.push(mode);
        data.extend(&self.body);
        data.extend(slots);
        let len = data.len() as u32;
        data[..4].copy_from_slice(&(len - 4).to_le_bytes());
        data[4..8].copy_from_slice(&[0x93, 3, 23, 0xc6]);
        data[8..12].copy_from_slice(&(len - 12).to_be_bytes());
        Ok(data)
    }
}
