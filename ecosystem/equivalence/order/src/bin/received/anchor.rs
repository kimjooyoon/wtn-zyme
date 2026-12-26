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
        Self::parse(args, None)
    }

    fn parse(args: &Value, scope: Option<&str>) -> Result<Self, Fault> {
        let p = &args["purchase"];
        if args.as_object().is_none_or(|m| m.len() != 2)
            || p.as_object()
                .is_none_or(|m| m.len() != 4 + usize::from(scope.is_some()))
        {
            return Err(INVALID);
        }
        let ids = args["ids"].as_array().ok_or(INVALID)?;
        let terms = p["offers"].as_array().ok_or(INVALID)?;
        if p["v"] != if scope.is_some() { 2 } else { 1 }
            || !(1..=128).contains(&ids.len())
            || !(1..=256).contains(&terms.len())
        {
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
        let terms = deals::hash(base.as_bytes());
        let hash = if let Some(approval) = scope {
            deals::hash(
                &serde_json::to_vec(&("wtn-route-v1", approval, terms)).map_err(|_| INVALID)?,
            )
        } else {
            terms
        };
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

pub struct Approved {
    anchor: Anchor,
    scope: [u8; 32],
}

impl Approved {
    pub fn save(args: &Value) -> Result<Self, Fault> {
        let binding = args["purchase"]["approval"].as_str().ok_or(INVALID)?;
        let scope = digest(binding)?;
        if lines::to_hex(&scope) != binding {
            return Err(INVALID);
        }
        Ok(Self {
            anchor: Anchor::parse(args, Some(binding))?,
            scope,
        })
    }

    pub fn frame(
        &self,
        versions: [[u8; 32]; 2],
        first: u64,
        mode: u8,
        slots: &[u8],
        extra: u8,
    ) -> Result<Vec<u8>, Fault> {
        let mut frame = self.anchor.frame(versions, first, mode, slots)?;
        frame.splice(110..110, [extra, 1].into_iter().chain(self.scope));
        let size = frame.len() as u32;
        frame[..4].copy_from_slice(&(size - 4).to_le_bytes());
        frame[6] = 26;
        frame[8..12].copy_from_slice(&(size - 12).to_be_bytes());
        frame[12..44].copy_from_slice(&digest(&deals::hash(include_bytes!(
            "../../../received.approved.json"
        )))?);
        Ok(frame)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn sample(key: &str, maker: &str) -> Value {
        let line = format!("offer {key} mina 5 {maker}");
        let terms = deals::hash(format!("wtn quote v2\n0\n{line}").as_bytes());
        let binding = "a".repeat(64);
        let quote = deals::hash(&serde_json::to_vec(&("wtn-route-v1", &binding, terms)).unwrap());
        json!({"ids":[key],"purchase":{"v":2,"free":0,"quote_id":quote,"approval":binding,"offers":[line]}})
    }

    #[test]
    fn scoped_ascii() {
        let args = sample("kit.p00", "mill");
        assert!(Anchor::save(&args).is_err());
        let grant = Approved::save(&args).unwrap();
        let frame = grant.frame([[0; 32]; 2], 1, 2, &[], 0).unwrap();
        assert_eq!(frame[6], 26);
        assert_eq!(&frame[110..112], &[0, 1]);
        assert_eq!(&frame[112..144], &[170; 32]);
        assert_eq!(&frame[199..201], &7u16.to_le_bytes());
        assert_eq!(&frame[201..], b"kit.p00");
    }

    #[test]
    fn cross_script_controls() {
        let mut args = sample("kit.p00", "mill");
        args["purchase"]["approval"] = format!("{}\u{430}", "a".repeat(62)).into();
        assert_eq!(Approved::save(&args).err(), Some(INVALID));
        let mut args = sample("kit.p00", "mill");
        let p = args["purchase"].as_object_mut().unwrap();
        let binding = p.remove("approval").unwrap();
        p.insert("\u{430}pproval".into(), binding);
        assert_eq!(Approved::save(&args).err(), Some(INVALID));
        assert_eq!(
            Approved::save(&sample("kit.p00", "m\u{456}ll")).err(),
            Some(INVALID)
        );
    }

    #[test]
    fn stored_key_bytes() {
        assert_eq!(
            Approved::save(&sample("kit.\u{3b2}", "mill")).err(),
            Some(INVALID)
        );
        let data: Value =
            serde_json::from_slice(include_bytes!("../../../received.direct.json")).unwrap();
        let key = data["ids"][0].as_str().unwrap();
        assert!(!key.is_ascii());
        let saved = Approved::save(&sample(key, "mill")).unwrap();
        let frame = saved.frame([[0; 32]; 2], 1, 0, &[], 0).unwrap();
        assert_eq!(&frame[199..201], &(0x8000 | key.len() as u16).to_le_bytes());
        assert_eq!(&frame[201..], key.as_bytes());
    }
}
