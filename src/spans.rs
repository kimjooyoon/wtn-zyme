use crate::{R, Value, json, tranche::Step};
use std::collections::BTreeMap;

const SIZE: usize = 4096;
const RECORDS: usize = 256;
type Extent = [usize; 2];

#[rustfmt::skip]
pub(crate) const STEPS: &[Step] = &[
    Step {
        id: 1180, key: "byte_conservation.record_span_partition", name: "span_split",
        fields: &["raw_hex","record_lengths:1..4096*"],
        tags: "span_split partition exact batch bytes",
        out: "ordered:[start,end)*", after: None,
    },
    Step {
        id: 1181, key: "byte_conservation.exact_consumption_gate", name: "span_stop",
        fields: &["size","[start,end,stop]*"],
        tags: "span_stop parser suffix gate",
        out: "complete,count|unconsumed,record,at,end", after: Some(1180),
    },
    Step {
        id: 1182, key: "byte_conservation.payload_identity_map", name: "span_map",
        fields: &["body_hex","log_hex","[body_start,body_end,log_start,log_end]*"],
        tags: "span_map payload identity bytes order",
        out: "equal,ranges|changed,record,body_at,log_at", after: Some(1181),
    },
    Step {
        id: 1183, key: "byte_conservation.whole_record_budget", name: "span_budget",
        fields: &["record_lengths","[prefix,per_record,suffix]","limit_B"],
        tags: "span_budget framing bound whole prefix",
        out: "[count,encoded_B,remaining_payload_B]", after: Some(1180),
    },
    Step {
        id: 1184, key: "byte_conservation.append_prefix_witness", name: "span_prefix",
        fields: &["original_hex","append_hex","observed_hex"],
        tags: "span_prefix append witness preserved",
        out: "exact,start,end|changed,at", after: Some(1182),
    },
    Step {
        id: 1185, key: "byte_conservation.refusal_quarantine_boundary", name: "span_refusal",
        fields: &["original_hex","old_lengths","observed_hex"],
        tags: "span_refusal refused staged write safe prefix",
        out: "unchanged,size,count|quarantine,safe_B,record,at", after: Some(1184),
    },
    Step {
        id: 1186, key: "byte_conservation.torn_tail_disposition", name: "span_torn",
        fields: &["durable_hex","batch_hex","batch_lengths","observed_hex"],
        tags: "span_torn fragment disposition trusted boundary",
        out: "[complete|torn|quarantine,safe_B,untrusted_B,first_difference|null]", after: Some(1180),
    },
    Step {
        id: 1187, key: "byte_conservation.alias_read_coalescing", name: "span_alias",
        fields: &["snapshot","grants:[id,start,end]*","request_snapshot","order_ids*"],
        tags: "span_alias coalesce authorized identical ranges",
        out: "hold|[snapshot,ranges,indices]", after: Some(1182),
    },
    Step {
        id: 1188, key: "byte_conservation.append_reconciliation", name: "span_reconcile",
        fields: &["original_hex","batch_hex","observed_hex","committed|refused|null"],
        tags: "span_reconcile lost reply duplicate append",
        out: "[already_present|missing|ambiguous,retry:false]", after: Some(1184),
    },
    Step {
        id: 1189, key: "byte_conservation.byte_counterexample_locator", name: "span_diff",
        fields: &["reference_hex","record_lengths","candidate_hex"],
        tags: "span_diff counterexample byte ownership",
        out: "equal|changed,at,record|null", after: Some(1180),
    },
];
fn list(x: &Value) -> Option<&[Value]> {
    let a = x.as_array()?;
    (a.len() <= RECORDS).then_some(a)
}

fn num(x: &Value) -> Option<usize> {
    usize::try_from(x.as_u64()?)
        .ok()
        .filter(|&n| n <= 1_000_000_000)
}

fn tuple<const N: usize>(x: &Value) -> Option<[usize; N]> {
    let a = list(x)?;
    if a.len() != N {
        return None;
    }
    let mut v = [0; N];
    for (t, x) in v.iter_mut().zip(a) {
        *t = num(x)?;
    }
    Some(v)
}

fn data(x: &Value, size: usize) -> Option<&str> {
    let s = x.as_str()?;
    (s.len() <= 2 * size
        && s.len().is_multiple_of(2)
        && s.bytes().all(|b| matches!(b,b'0'..=b'9'|b'a'..=b'f')))
    .then_some(s)
}

fn extent(start: usize, end: usize, n: usize) -> Option<Extent> {
    (start < end && end <= n).then_some([start, end])
}

fn layout(v: &Value, n: usize) -> Option<Vec<Extent>> {
    let lengths = list(v)?;
    let mut start = 0;
    let mut spans = Vec::with_capacity(lengths.len());
    for val in lengths {
        let end = start + num(val)?;
        spans.push(extent(start, end, n)?);
        start = end;
    }
    (start == n).then_some(spans)
}

fn mismatch(a: &str, b: &str) -> Option<usize> {
    if a == b {
        return None;
    }
    let pos = a
        .bytes()
        .zip(b.bytes())
        .position(|(x, y)| x != y)
        .unwrap_or(a.len().min(b.len()));
    Some(pos / 2)
}

fn prefix(a: &str, b: &str, out: &str) -> Option<usize> {
    let n = a.len().min(out.len());
    mismatch(a, &out[..n]).or_else(|| mismatch(b, &out[n..]).map(|i| i + n / 2))
}

fn stop(size: usize, rows: &[Value]) -> Option<Value> {
    if size > SIZE {
        return None;
    }
    let mut cursor = 0;
    let mut gap = None;
    for (i, row) in rows.iter().enumerate() {
        let [s, e, p] = tuple(row)?;
        extent(s, e, size)?;
        if s != cursor || p < s || p > e {
            return None;
        }
        if gap.is_none() && p != e {
            gap = Some(json!(["unconsumed", i, p, e]));
        }
        cursor = e;
    }
    (cursor == size).then(|| gap.unwrap_or_else(|| json!(["complete", rows.len()])))
}

fn mapping(body: &str, log: &str, rows: &[Value]) -> Option<Value> {
    let (mut src, mut dest) = (0, 0);
    let mut first = None;
    for (i, row) in rows.iter().enumerate() {
        let [a, b, c, d] = tuple(row)?;
        extent(a, b, body.len() / 2)?;
        extent(c, d, log.len() / 2)?;
        if a != src || c < dest || b - a != d - c {
            return None;
        }
        if first.is_none()
            && let Some(p) = mismatch(&body[2 * a..2 * b], &log[2 * c..2 * d])
        {
            first = Some(json!(["changed", i, a + p, c + p]));
        }
        (src, dest) = (b, d);
    }
    (src == body.len() / 2).then(|| first.unwrap_or_else(|| json!(["equal", rows])))
}

fn budget(rows: &[Value], frame: [usize; 3], limit: usize) -> Option<Value> {
    let [pre, per, tail] = frame;
    let mut total = 0;
    let mut used = [0, 0, 0];
    for (i, r) in rows.iter().enumerate() {
        let n = num(r)?;
        total += n;
        if n == 0 || total > SIZE {
            return None;
        }
        let cost = pre + tail + per * (i + 1) + total;
        if cost <= limit {
            used = [i + 1, cost, total];
        }
    }
    Some(json!([used[0], used[1], total - used[2]]))
}

fn torn(base: &str, bytes: &str, parts: &Value, out: &str) -> Option<Value> {
    let spans = layout(parts, bytes.len() / 2)?;
    let size = out.len() / 2;
    let old = base.len() / 2;
    let diff = prefix(base, bytes, out);
    let bound = diff.unwrap_or(size);
    let safe = if bound < old {
        0
    } else {
        old + spans
            .iter()
            .take_while(|r| r[1] <= bound - old)
            .last()
            .map_or(0, |r| r[1])
    };
    let state = match diff {
        None => "complete",
        Some(i) if i == size && i >= old => "torn",
        _ => "quarantine",
    };
    Some(json!([state, safe, size - safe, diff]))
}

fn alias(pin: u64, grants: &[Value], revision: u64, requests: &[Value]) -> Option<Value> {
    let mut allowed = BTreeMap::new();
    for row in grants {
        let [id, s, e] = tuple(row)?;
        if allowed.insert(id, extent(s, e, SIZE)?).is_some() {
            return None;
        }
    }
    let mut unique = BTreeMap::new();
    let mut ranges = vec![];
    let mut project = vec![];
    for key in requests {
        let id = num(key)?;
        let Some(&r) = allowed.get(&id).filter(|_| pin == revision) else {
            return Some(json!(["hold"]));
        };
        let idx = *unique.entry(r).or_insert_with(|| {
            ranges.push(r);
            ranges.len() - 1
        });
        project.push(idx);
    }
    if pin != revision {
        return Some(json!(["hold"]));
    }
    Some(json!([pin, ranges, project]))
}

fn apply(name: &str, args: &[&Value]) -> Option<Value> {
    match (name, args) {
        ("span_split", [x, rows]) => Some(json!(layout(rows, data(x, SIZE)?.len() / 2)?)),
        ("span_stop", [n, rows]) => stop(num(n)?, list(rows)?),
        ("span_map", [x, y, rows]) => mapping(data(x, SIZE)?, data(y, SIZE)?, list(rows)?),
        ("span_budget", [rows, frame, limit]) => budget(list(rows)?, tuple(frame)?, num(limit)?),
        ("span_prefix", [a, b, o]) => {
            let (a, b, o) = (data(a, SIZE)?, data(b, SIZE)?, data(o, SIZE * 2)?);
            Some(match prefix(a, b, o) {
                None => json!(["exact", a.len() / 2, o.len() / 2]),
                Some(i) => json!(["changed", i]),
            })
        }
        ("span_refusal" | "span_diff", [a, rows, o]) => {
            let (a, o) = (data(a, SIZE)?, data(o, SIZE * 2)?);
            let spans = layout(rows, a.len() / 2)?;
            let refusal = name == "span_refusal";
            let Some(i) = mismatch(a, o) else {
                return Some(if refusal {
                    json!(["unchanged", a.len() / 2, spans.len()])
                } else {
                    json!(["equal"])
                });
            };
            let owner = spans.partition_point(|r| r[1] <= i);
            Some(if refusal {
                json!([
                    "quarantine",
                    spans.get(owner).map_or(a.len() / 2, |r| r[0]),
                    owner,
                    i
                ])
            } else {
                json!(["changed", i, (owner < spans.len()).then_some(owner)])
            })
        }
        ("span_torn", [base, b, parts, o]) => {
            torn(data(base, SIZE)?, data(b, SIZE)?, parts, data(o, SIZE * 2)?)
        }
        ("span_alias", [p, g, r, q]) => alias(p.as_u64()?, list(g)?, r.as_u64()?, list(q)?),
        ("span_reconcile", [a, b, o, reply]) => {
            let (a, b, o) = (data(a, SIZE)?, data(b, SIZE)?, data(o, SIZE * 3)?);
            if b.is_empty() || !(reply.is_null() || *reply == "committed" || *reply == "refused") {
                return None;
            }
            let state = if o == a && *reply != "committed" {
                "missing"
            } else if prefix(a, b, o).is_none() && *reply != "refused" {
                "already_present"
            } else {
                "ambiguous"
            };
            Some(json!([state, false]))
        }
        _ => None,
    }
}

pub(crate) fn run(name: &str, params: &[&Value]) -> R<Value> {
    apply(name, params).ok_or((27, 0))
}
