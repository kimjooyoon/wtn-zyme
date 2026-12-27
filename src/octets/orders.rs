use super::{
    body::{Reply, denial},
    *,
};

#[derive(Default)]
struct Page<'a> {
    pin: Option<&'a str>,
    ids: BTreeSet<&'a str>,
}

impl<'a> Page<'a> {
    fn insert(&mut self, source: &'a Value) -> Option<Source<'a>> {
        let key = Source::parse(source)?;
        (self.pin.get_or_insert(key.pin) == &key.pin && self.ids.insert(key.id)).then_some(key)
    }
}

fn first_change(
    key: Source<'_>,
    approved: &Value,
    body: Option<&[u8]>,
) -> Option<Option<(u64, u64)>> {
    let mut start = 0;
    let mut first = None;
    for chunk in rows(approved, 1, LIMIT)? {
        let want = Identity::parse(chunk)?;
        let end = start + want.size;
        if end > LIMIT {
            return None;
        }
        if let Some(bytes) = body
            && first.is_none()
            && !bytes
                .get(start..end)
                .is_some_and(|slice| want.matches(slice))
        {
            first = Some((key.at(start)?, key.at(end)?));
        }
        start = end;
    }
    let approved_end = key.at(start)?;
    if let Some(bytes) = body {
        let actual_end = key.at(bytes.len())?;
        if actual_end > approved_end && first.is_none() {
            first = Some((approved_end, actual_end));
        }
    }
    Some(first)
}

pub(super) fn changes(approved: &Value, received: &Value) -> Option<Value> {
    let mut data = BTreeMap::new();
    for item in rows(received, 0, 256)? {
        let [source, reply] = row(item)?;
        let key = Source::parse(source)?;
        if data.insert(key.id, (key, Reply::parse(reply)?)).is_some() {
            return None;
        }
    }
    let mut page = Page::default();
    let mut changed = Vec::new();
    let mut unresolved = Vec::new();
    for item in rows(approved, 1, 256)? {
        let [source, chunks] = row(item)?;
        let key = page.insert(source)?;
        let body = match data.remove(key.id) {
            Some((other, _)) if other != key => return None,
            Some((_, Reply::Original(bytes))) => Some(bytes),
            _ => {
                unresolved.push(key.id);
                None
            }
        };
        if let Some((start, end)) = first_change(key, chunks, body.as_deref())? {
            changed.push((key.id, start, end));
        }
    }
    data.is_empty()
        .then(|| json!({"mismatches":changed,"unresolved":unresolved}))
}

pub(super) fn denials(expected: &Value, denied: &Value) -> Option<Value> {
    let mut by_id = BTreeMap::new();
    for item in rows(denied, 1, 256)? {
        let [name, value] = row(item)?;
        if by_id.insert(id(name)?, denial(value)?).is_some() {
            return None;
        }
    }
    let mut reasons = Vec::new();
    for item in rows(expected, 1, 256)? {
        let [name, identity] = row(item)?;
        let same = by_id.remove(id(name)?)? == Identity::parse(identity)?;
        reasons.push(if same { "missing_scope" } else { "mismatch" });
    }
    by_id
        .is_empty()
        .then(|| json!({"reasons":reasons,"requests":[]}))
}

enum Decision<'a> {
    Equal(Identity<'a>),
    Missing,
    Blocked,
}

fn decision(v: &Value) -> Option<(Source<'_>, Decision<'_>)> {
    let (source, rest) = v.as_array()?.split_first()?;
    let key = Source::parse(source)?;
    let result = match rest {
        [status, body] => {
            let got = Identity::parse(body)?;
            key.at(got.size)?;
            match status.as_str()? {
                "equal" => Decision::Equal(got),
                "different" => Decision::Blocked,
                _ => return None,
            }
        }
        [status] if status == "original_read_needed" => Decision::Missing,
        [status] if status == "withheld" => Decision::Blocked,
        _ => return None,
    };
    Some((key, result))
}

pub(super) fn phase(v: &Value) -> Option<&str> {
    v.as_str().filter(|p| {
        matches!(
            *p,
            "offered"
                | "cancelled"
                | "ignored"
                | "open"
                | "doubted"
                | "disputed"
                | "paid"
                | "refuted"
                | "lapsed"
                | "given"
                | "funding"
        )
    })
}

pub(super) fn join(reads: &Value, include: &Value, claims: &Value) -> Option<Value> {
    let include = include.as_bool()?;
    let mut known = BTreeMap::new();
    for item in rows(reads, 0, 256)? {
        let (key, result) = decision(item)?;
        if known.insert(key.id, (key, result)).is_some() {
            return None;
        }
    }
    let mut page = Page::default();
    let mut reusable = Vec::new();
    let mut unresolved = Vec::new();
    for item in rows(claims, 1, 256)? {
        let [source, status, expected, visible, text @ ..] = item.as_array()?.as_slice() else {
            return None;
        };
        let key = page.insert(source)?;
        let status = phase(status)?;
        let want = Identity::parse(expected)?;
        key.at(want.size)?;
        let visible = visible.as_bool()?;
        let prior = match known.remove(key.id) {
            Some((other, _)) if other != key => return None,
            Some((_, result)) => result,
            None => Decision::Missing,
        };
        let exact = match (include, text) {
            (false, []) => None,
            (true, [Value::Null]) => Some(false),
            (true, [value]) => match Reply::parse(value)? {
                Reply::Original(bytes) => Some(visible && want.matches(&bytes)),
                Reply::Withheld => Some(false),
                Reply::Display => None,
            },
            _ => return None,
        };
        let reuse = match prior {
            Decision::Equal(got) => got == want && exact != Some(false),
            Decision::Missing => exact == Some(true),
            Decision::Blocked => false,
        };
        if visible && reuse {
            reusable.push((key.id, status, expected));
        } else {
            unresolved.push(key.id);
        }
    }
    known
        .is_empty()
        .then(|| json!({"reusable":reusable,"unresolved":unresolved}))
}
