use super::*;
use serde::Deserialize;
use serde_json::{Value, json};
use wtn_zyme::flow::Flow;

impl Host {
    pub fn feedback(&mut self, frame: &Value) -> R<Value> {
        let [_, mode, rev, spec, inputs] = frame.as_array().ok_or((27, 0))?.as_slice() else {
            return Err((27, 0));
        };
        let mode = match mode.as_u64() {
            Some(m @ (1 | 3)) => m as u8,
            _ => return Err((27, 1)),
        };
        let expected = Revision::deserialize(rev).map_err(|_| (27, 2))?;
        let flow = Flow::compile(spec)?;
        if self.uncertain {
            return Err((21, 0));
        }
        let (guard, mut at) = self.lock(true)?;
        let (_, current) = self.store.read_versioned().map_err(|_| (10, 0))?;
        if revision(&current)? != expected {
            return Err((19, 0));
        }
        let mut doc = if at == 0 {
            Ledger::default()
        } else {
            store(&self.file).suppose("", "").map_err(|_| (10, 0))?
        };
        drop(guard);
        let mut single = Request {
            mode,
            expected: Some(expected),
            extended: false,
            events: vec![[0; 4]],
        };
        let mut events = vec![];
        let mut receipts = vec![];
        let mut debit = 0;
        let mut count = 0;
        let result = flow.drive(inputs, |evt| {
            let i = events.len();
            single.events[0] = evt;
            self.scope.authorize(&single).map_err(|(c, _)| (c, i))?;
            let r = if evt[0] <= 1 {
                row(&doc, evt, false)
            } else if valid(evt, false)
                && let Some(entry) = line(&doc, evt)
                && doc.add(at, &entry).is_ok()
            {
                count += 1;
                debit += evt[3];
                if debit > self.scope.remaining || count > self.scope.writes {
                    return Err((18, i));
                }
                at += entry.len() as u64 + 1;
                row(&doc, evt, false)
            } else {
                [0; 11]
            };
            events.push(evt);
            receipts.push(r);
            Ok(r)
        })?;
        single.events = events;
        let mut reply = self.execute(single)?;
        if reply.6 != receipts || reply.4 != debit || reply.5 != count {
            self.uncertain = true;
            return Err((21, 0));
        }
        if spec[4] == 2 {
            reply.6.clear()
        }
        Ok(json!([
            41,
            reply,
            result.state,
            result.last,
            result.consumed,
            result.emitted
        ]))
    }
}
