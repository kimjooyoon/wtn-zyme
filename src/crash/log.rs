use super::*;

pub(super) struct Group {
    pub key: u16,
    pub end: usize,
    pub members: Vec<(u16, Vec<u8>)>,
}

struct Frame {
    group: u16,
    intent: u16,
    len: u16,
    body: Vec<u8>,
    end: usize,
}

fn frames(v: &Value) -> Option<(usize, usize, Vec<Frame>)> {
    let [seen, flush, raw] = rows(v)? else {
        return None;
    };
    let (seen, flush) = (number(seen)?, number(flush)?);
    let mut end = 0;
    let mut payload = 0;
    let mut frames = Vec::new();
    for row in rows(raw)? {
        let [group, intent, len, body] = rows(row)? else {
            return None;
        };
        let group = id(group)?;
        let intent = u16::try_from(intent.as_u64()?).ok()?;
        let len = u16::try_from(len.as_u64()?).ok()?;
        let body = bytes(body)?;
        end += 6 + body.len();
        if intent != 0 {
            payload += body.len();
            if payload > IMAGE {
                return None;
            }
        }
        frames.push(Frame {
            group,
            intent,
            len,
            body,
            end,
        });
    }
    (flush <= seen && seen <= end).then_some((seen, flush, frames))
}

#[derive(Default)]
pub(super) struct Log {
    pub safe: usize,
    pub ignored: usize,
    pub results: BTreeMap<u16, (u16, Vec<u8>)>,
    pub groups: Vec<Group>,
    pub pending: Vec<u16>,
    pub pin: String,
}

type Damage = (usize, &'static str);

impl Log {
    pub fn scan(stream: &Value) -> Option<Result<Self, Damage>> {
        let (seen, flush, frames) = frames(stream)?;
        let mut log = Self::default();
        let mut group = None;
        let mut members = Vec::new();
        let mut complete = 0;
        for frame in frames {
            let pos = log.safe;
            if frame.end > flush {
                break;
            }
            if usize::from(frame.len) != frame.body.len() || frame.len == 0 {
                return Some(Err((pos, "length")));
            }
            let key = *group.get_or_insert(frame.group);
            if frame.group != key {
                return Some(Err((pos, "group")));
            }
            let prior = log.groups.iter().find(|g| g.key == key);
            if frame.intent != 0 {
                let member = (frame.intent, frame.body);
                if members.iter().any(|(intent, _)| *intent == member.0) {
                    return Some(Err((pos, "duplicate")));
                }
                if let Some(old) = prior {
                    if old.members.get(members.len()) != Some(&member) {
                        return Some(Err((pos, "conflict")));
                    }
                } else if log.results.contains_key(&member.0) {
                    return Some(Err((pos, "intent")));
                }
                members.push(member);
            } else {
                if members.is_empty() || frame.body != (members.len() as u16).to_be_bytes() {
                    return Some(Err((pos, "marker")));
                }
                if let Some(old) = prior {
                    if old.members.len() != members.len() {
                        return Some(Err((pos, "conflict")));
                    }
                    members.clear();
                } else {
                    for (intent, value) in &members {
                        log.results.insert(*intent, (key, value.clone()));
                    }
                    log.groups.push(Group {
                        key,
                        end: frame.end,
                        members: std::mem::take(&mut members),
                    });
                }
                group = None;
            }
            complete += 1;
            log.safe = frame.end;
        }
        log.ignored = seen - log.safe;
        log.pending = members.into_iter().map(|(id, _)| id).collect();
        log.pin = hash(&json!([
            "zyme.crash.log",
            1,
            &rows(&stream[2])?[..complete]
        ]));
        Some(Ok(log))
    }

    pub fn image(&self, n: usize) -> (String, Vec<(u16, usize)>) {
        let mut data = Vec::new();
        let mut offsets = Vec::new();
        for group in self.groups.iter().take(n) {
            for (id, body) in &group.members {
                data.extend_from_slice(body);
                offsets.push((*id, data.len()));
            }
        }
        (hex::encode(data), offsets)
    }
}
