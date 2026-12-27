use super::*;

const LINE: usize = 262_144;
pub(super) const MAX: usize = 8 << 20;

pub(super) fn decode(bytes: &[u8], count: usize) -> R<Vec<Value>> {
    if !(1..=512).contains(&count) {
        return Err("delivery_count");
    }
    if bytes.len() > MAX {
        return Err("delivery_size");
    }
    let body = bytes.strip_suffix(b"\n").ok_or("delivery_lf")?;
    let mut answers = Vec::with_capacity(count);
    for line in body.split(|b| *b == b'\n') {
        if answers.len() == count {
            return Err("delivery_count");
        }
        if line.is_empty() || line.len() > LINE || line.contains(&b'\r') {
            return Err("delivery_line");
        }
        answers.push(crate::record::record(line).map_err(|_| "delivery_record")?);
    }
    if answers.len() != count {
        return Err("delivery_count");
    }
    Ok(answers)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_or_blank_lines() {
        for bytes in [b"".as_slice(), b"{}", b"\n", b"{}\r\n", b" \t\n"] {
            assert!(decode(bytes, 1).is_err());
        }
        assert!(decode(b"{}\n", 2).is_err());
        assert!(decode(b"{}\n\n[]\n", 3).is_err());
    }

    #[test]
    fn excess_responses() {
        assert!(decode(b"{}\n", 0).is_err());
        assert!(decode(b"{}\n[]\n", 1).is_err());
        assert!(decode(b"{}\n\n", 1).is_err());
        assert!(decode(&b"0\n".repeat(513), 513).is_err());
        assert_eq!(decode(&b"0\n".repeat(512), 512).unwrap().len(), 512);
    }

    #[test]
    fn duplicate_keys_at_any_depth() {
        assert!(decode(b"{\"id\":0,\"id\":0}\n", 1).is_err());
        assert!(decode(b"[]\n[{\"body\":{\"a\":1,\"\\u0061\":2}}]\n", 2).is_err());
        assert!(decode(b"[{\"a\":\":\"},{\"a\":\"\\\"\"}]\n", 1).is_ok());
    }

    #[test]
    fn line_bound_excludes_lf() {
        assert!(decode(b"0\n", 1).is_ok());
        let at_limit = format!("\"{}\"\n", "x".repeat(LINE - 2));
        assert!(decode(at_limit.as_bytes(), 1).is_ok());
        let over = format!("\"{}\"\n", "x".repeat(LINE - 1));
        assert!(decode(over.as_bytes(), 1).is_err());
    }
}
