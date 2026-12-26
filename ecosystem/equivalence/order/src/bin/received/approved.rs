use super::{R, Value, follow::sequence, span, take};

pub(crate) const SPEC: &[u8] = include_bytes!("../../../received.approved.json");

pub(super) struct Approval {
    pub extra: u8,
    pub stored: bool,
    pub domain: String,
    pub binding: String,
}

impl Approval {
    pub(super) fn decode(data: &mut &[u8]) -> R<Self> {
        let control = take(data, 2)?;
        if control[1] > 1 {
            return Err((26, 0));
        }
        let binding = lines::to_hex(take(data, 32)?);
        let spec: Value = serde_json::from_slice(SPEC).map_err(|_| (27, 0))?;
        if spec["kernels"][0][1] != deals::hash(super::SPEC)
            || spec["kernels"][1][1] != deals::hash(sequence::SPEC)
            || spec["reference"][1] != deals::hash(span::SPEC)
            || spec["approval"] != 2
        {
            return Err((31, 2));
        }
        Ok(Self {
            extra: control[0],
            stored: control[1] == 1,
            domain: spec["domain"].as_str().ok_or((27, 0))?.to_owned(),
            binding,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prefix() {
        let mut bytes = [0; 35];
        for size in 0..34 {
            assert_eq!(Approval::decode(&mut &bytes[..size]).err(), Some((27, 0)));
        }
        for extra in [0, 1, 255] {
            bytes[0] = extra;
            for stored in [0, 1, 2, 255] {
                bytes[1] = stored;
                let mut data = bytes.as_slice();
                let grant = Approval::decode(&mut data);
                if stored > 1 {
                    assert_eq!(grant.err(), Some((26, 0)));
                } else {
                    let v = grant.unwrap();
                    assert_eq!(v.extra, extra);
                    assert_eq!(v.stored, stored == 1);
                    assert_eq!(v.binding, "0".repeat(64));
                    assert_eq!(v.domain, "wtn-route-v1");
                    assert_eq!(data, &[0]);
                }
            }
        }
    }
}
