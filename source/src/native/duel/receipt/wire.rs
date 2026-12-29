use super::{Result, Value, check, hash, json};
use flate2::{Compression, Decompress, FlushDecompress, Status, write::ZlibEncoder};
use std::io::Write;

const WIRE: usize = 384 << 10;
const MAX: usize = WIRE * 2;
pub(crate) const LIMITS: [usize; 2] = [WIRE, MAX];

fn bound(n: usize, limit: usize) -> Result<()> {
    if n > limit {
        return Err(format!("pair_bytes_{n}_{limit}").into());
    }
    Ok(())
}

pub(in crate::native::duel) fn encode(v: Value) -> Result<Value> {
    check(v.is_object(), "pair_object")?;
    let raw = serde_json::to_vec(&v)?;
    if raw.len() < WIRE {
        return Ok(v);
    }
    drop(v);
    bound(raw.len(), MAX)?;
    let mut writer = ZlibEncoder::new(Vec::new(), Compression::new(4));
    writer.write_all(&raw)?;
    let packed = writer.finish()?;
    let mut frame = json!([68, 1, raw.len(), hash(&raw), ""]);
    drop(raw);
    bound(
        serde_json::to_vec(&frame)?.len() + 2 * packed.len() + 1,
        WIRE,
    )?;
    frame[4] = Value::String(hex::encode(packed));
    Ok(frame)
}

pub(in crate::native::duel) fn read(file: &str) -> Result<Value> {
    let raw = crate::gate::read(file, WIRE as u64)?;
    let v = crate::record::record(&raw)?;
    if v.is_object() {
        return Ok(v);
    }
    decode(v)
}

pub(in crate::native::duel) fn decode(v: Value) -> Result<Value> {
    if v.is_object() {
        bound(serde_json::to_vec(&v)?.len(), MAX)?;
        return Ok(v);
    }
    let Some([op, ver, n, digest, data]) = v.as_array().map(Vec::as_slice) else {
        return Err("pair_envelope".into());
    };
    check(
        *op == 68 && *ver == 1 && crate::record::digest(digest),
        "pair_format",
    )?;
    let len = n
        .as_u64()
        .filter(|n| (WIRE as u64..=MAX as u64).contains(n))
        .ok_or("pair_extent")? as usize;
    bound(serde_json::to_vec(&v)?.len() + 1, WIRE)?;
    let data = data.as_str().ok_or("pair_payload")?;
    check(!data.bytes().any(|c| c.is_ascii_uppercase()), "pair_hex")?;
    let packed = hex::decode(data)?;
    let mut decoder = Decompress::new(true);
    let mut raw = vec![0; len + 1];
    let status = decoder.decompress(&packed, &mut raw, FlushDecompress::Finish)?;
    check(
        status == Status::StreamEnd
            && decoder.total_in() == packed.len() as u64
            && decoder.total_out() == len as u64,
        "pair_stream",
    )?;
    raw.truncate(len);
    check(*digest == hash(&raw), "pair_digest")?;
    let restored = crate::record::record(&raw)?;
    check(
        restored.is_object() && serde_json::to_vec(&restored)? == raw,
        "pair_canonical",
    )?;
    Ok(restored)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn record(n: usize) -> Value {
        let key = json!({"raw":""});
        json!({"raw":"a".repeat(n-key.to_string().len())})
    }

    #[test]
    fn full_pair_sheet_preserves_all_samples_under_the_wire_limit() -> Result<()> {
        let mut seed = 517u32;
        let mut sample = || {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            1_000_000 + seed % 9_000_000
        };
        let rows: Vec<_> = (0..360 * 31)
            .map(|i| {
                [
                    i % 31,
                    i % 2,
                    sample(),
                    (900 + sample() % 256) * 4096,
                    sample(),
                    (800 + sample() % 256) * 4096,
                ]
            })
            .collect();
        let receipt = json!({"raw":rows});
        let frame = encode(receipt.clone())?;
        assert_eq!(frame[0], 68);
        assert!(serde_json::to_vec(&frame)?.len() < WIRE);
        assert_eq!(decode(frame)?, receipt);
        Ok(())
    }

    #[test]
    fn receipt_bytes_round_trip_at_every_boundary() -> Result<()> {
        for n in [WIRE - 1, WIRE, WIRE + 1, MAX] {
            let v = record(n);
            let frame = encode(v.clone())?;
            assert_eq!(frame.is_object(), n < WIRE);
            assert!(serde_json::to_vec(&frame)?.len() < WIRE);
            assert_eq!(decode(frame)?, v);
        }
        assert!(encode(record(MAX + 1)).is_err());
        assert!(decode(record(MAX + 1)).is_err());
        Ok(())
    }

    #[test]
    fn receipt_requires_one_exact_stream_and_one_canonical_object() -> Result<()> {
        let v = encode(record(WIRE + 50))?;
        let body = v[4].as_str().unwrap();
        for (i, x) in [
            (0, json!(69)),
            (1, json!(0)),
            (2, json!(WIRE - 1)),
            (2, json!(MAX + 1)),
            (2, json!(WIRE + 49)),
            (2, json!(WIRE + 51)),
            (3, json!("0".repeat(64))),
            (4, json!(&body[..body.len() - 2])),
            (4, json!(body.to_owned() + "00")),
            (4, json!(body.repeat(2))),
            (4, json!(body.to_ascii_uppercase())),
            (4, json!("00".repeat(WIRE / 2))),
        ] {
            let mut f = v.clone();
            f[i] = x;
            assert!(decode(f).is_err());
        }
        let large = "a".repeat(WIRE);
        for raw in [
            format!(r#"{{"k":"{large}","k":1}}"#),
            format!(r#"{{"k": "{large}"}}"#),
            format!(r#"["{large}"]"#),
        ] {
            let mut z = ZlibEncoder::new(Vec::new(), Compression::fast());
            z.write_all(raw.as_bytes())?;
            let f = json!([
                68,
                1,
                raw.len(),
                hash(raw.as_bytes()),
                hex::encode(z.finish()?)
            ]);
            assert!(decode(f).is_err());
        }
        Ok(())
    }
}
