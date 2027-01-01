use super::{
    BAD, HEAD, ID, INDEX, LIVE, R, SECONDS, SUITE, Serialize, SerializeStruct, Serializer, Value,
    decoded, hash, json,
};

pub(super) const LIMIT: usize = 6144;

struct Scope<'a> {
    purpose: &'a str,
    subject: String,
}

impl Serialize for Scope<'_> {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        let mut scope = s.serialize_struct("Scope", 4)?;
        scope.serialize_field("purpose", self.purpose)?;
        scope.serialize_field("height", &2u64)?;
        scope.serialize_field("parent", HEAD)?;
        scope.serialize_field("subject_sha256", &self.subject)?;
        scope.end()
    }
}

pub(super) fn contract() -> Value {
    json!({"input":["independent_pins[6]","retained_challenge_base64","now_s","elapsed_s","plan.statement","prompt_utf8_with_lf","reply|null (optional)"],
        "suite":SUITE,"ttl_s":SECONDS,"max_prompt_bytes":LIMIT,"roles":LIVE,
        "requires":"external plan and challenge pins","checks":"scope_bytes_only"})
}

pub(super) fn purpose(index: usize) -> &'static str {
    match index {
        4 | 5 => "transfer",
        6 => "checkpoint",
        _ => LIVE[index],
    }
}

pub(super) fn message(
    s: &Value,
    domain: &str,
    slot: usize,
    purpose: &str,
    subject: String,
) -> R<Vec<u8>> {
    serde_json::to_vec(&(
        domain,
        &s[1],
        &s[2],
        &s[3],
        &s[11][slot],
        Scope { purpose, subject },
    ))
    .map_err(|_| BAD)
}

pub(super) fn check(
    pins: &Value,
    statement: &Value,
    challenge: &str,
    binding: &str,
    wire: &Value,
) -> R<()> {
    super::super::statement(pins, statement)?;
    let raw = wire
        .as_str()
        .filter(|v| v.len() <= LIMIT)
        .and_then(|s| s.strip_suffix('\n'))
        .ok_or(BAD)?;
    let envelope: Value = serde_json::from_str(raw).map_err(|_| BAD)?;
    let rows = envelope["messages"]
        .as_array()
        .filter(|a| a.len() == LIVE.len())
        .ok_or(BAD)?;
    let expected = json!({"id":ID,"suite":SUITE,"challenge":challenge,"messages":rows,
        "sign":false,"authority":[],"retry":false});
    if raw.as_bytes() != serde_json::to_vec(&expected).map_err(|_| BAD)? {
        return Err(BAD);
    }
    for (i, row) in rows.iter().enumerate() {
        let fault = (27, i);
        let [role, bytes] = row.as_array().ok_or(fault)?.as_slice() else {
            return Err(fault);
        };
        if role != LIVE[i] || *role != statement[10][INDEX[i]] {
            return Err(fault);
        }
        let message = message(
            statement,
            ID,
            INDEX[i],
            purpose(i),
            hash(&json!([ID, role, binding])),
        )
        .map_err(|_| fault)?;
        let len = message.len().div_ceil(3) * 4;
        let encoded = bytes.as_str().ok_or(fault)?;
        if message != decoded(encoded, len..=len).map_err(|_| fault)? {
            return Err(fault);
        }
    }
    Ok(())
}
