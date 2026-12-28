use super::{Context, R, Record, Reply, Value, json};

impl Record {
    pub(super) fn resume(&self, row: usize) -> Value {
        let mut next = json!({"get":self.id,"from":row});
        if let Some(c) = self.fragment.as_ref().filter(|c| c.row == row) {
            next["at"] = json!(c.next);
        }
        next
    }
}

pub(super) struct Cursor {
    row: usize,
    next: usize,
    body: String,
}

impl Cursor {
    fn read(&self, id: u32, count: usize, at: usize, left: u64, cap: u64) -> R<(Reply, usize)> {
        let row = self.row;
        let len = self.body.len();
        let header =
            Reply::measure(json!({"left":left,"part":"","next":{"get":id,"from":row,"at":len}}));
        let mut room = cap.checked_sub(header.charge).ok_or((4, row))?;
        let mut out = header.value;
        let mut stop = at;
        for &byte in &self.body.as_bytes()[at..] {
            let cost = if matches!(byte, b'"' | b'\\') { 4 } else { 1 };
            let Some(rest) = room.checked_sub(cost) else {
                break;
            };
            room = rest;
            stop += 1;
        }
        while !self.body.is_char_boundary(stop) {
            stop -= 1;
        }
        if stop <= at {
            return Err((4, row));
        }
        out["part"] = Value::String(self.body[at..stop].to_owned());
        if stop < len {
            out["next"]["at"] = json!(stop);
        } else if row + 1 < count {
            out["next"] = json!({"get":id,"from":row+1});
        } else {
            out.as_object_mut().unwrap().remove("next");
        }
        let answer = Reply::measure(out);
        if answer.charge > cap {
            return Err((4, row));
        }
        Ok((answer, stop))
    }
}

impl Context {
    pub(super) fn fragment(&mut self, key: &Value, row: usize, at: usize, cap: u64) -> R<Reply> {
        let id = key
            .as_u64()
            .and_then(|x| u32::try_from(x).ok())
            .ok_or((36, 0))?;
        let record = self
            .cache
            .iter_mut()
            .chain(&mut self.lookups)
            .find(|r| r.id == id)
            .ok_or((36, 0))?;
        let n = record.len();
        if row >= n {
            return Err((25, row));
        }
        if at == 0 && record.fragment.as_ref().is_none_or(|c| c.row != row) {
            record.fragment = Some(Box::new(Cursor {
                row,
                next: 0,
                body: serde_json::to_string(&record.row(row).ok_or((25, row))?)
                    .map_err(|_| (13, row))?,
            }));
        }
        let state = record
            .fragment
            .as_mut()
            .filter(|c| c.row == row && (at == 0 || at == c.next))
            .ok_or((36, row))?;
        let (reply, stop) = state.read(id, n, at, self.left, cap)?;
        if stop == state.body.len() {
            record.fragment = None;
            self.history.complete(id, row, 1);
        } else {
            state.next = stop;
        }
        Ok(reply)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn escaping_and_maximum_indices_keep_progress_inside_the_cap() {
        let body = serde_json::to_string(&json!({"text":"a\\\"\n\t\u{0000}\u{1f680}".repeat(700)}))
            .unwrap();
        let cursor = Cursor {
            row: 4095,
            next: 0,
            body,
        };
        for cap in [112, 113, 128, 255, 384, 4096] {
            let mut at = 0;
            let mut result = String::new();
            while at < cursor.body.len() {
                let (part, end) = cursor.read(u32::MAX, 4096, at, 1 << 24, cap).unwrap();
                assert!(at < end && part.charge <= cap);
                assert_eq!(
                    part.charge,
                    serde_json::to_vec(&part.value.to_string()).unwrap().len() as u64 + 5
                );
                result.push_str(part.value["part"].as_str().unwrap());
                if end < cursor.body.len() {
                    assert_eq!(part.value["next"]["at"], end);
                } else {
                    assert!(part.value.get("next").is_none());
                }
                at = end;
            }
            assert_eq!(result, cursor.body);
        }
    }
}
