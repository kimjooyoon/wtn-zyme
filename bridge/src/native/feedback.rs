use super::*;
use serde::Deserialize;
use serde_json::{Value, json};
use wtn_zyme::flow::Flow;

impl Host {
    pub fn feedback(&mut self, frame: &Value, pinned: Option<&Flow>) -> R<Value> {
        let [op, mode, rev, spec, inputs] = frame.as_array().ok_or((27, 0))?.as_slice() else {
            return Err((27, 0));
        };
        let mode = match mode.as_u64() {
            Some(m @ (1 | 3)) => m as u8,
            _ => return Err((27, 1)),
        };
        let expected = Revision::deserialize(rev).map_err(|_| (27, 2))?;
        let compiled;
        let flow = match pinned {
            None if op == 41 => {
                compiled = Flow::compile(spec)?;
                &compiled
            }
            Some(flow) if op == 40 => flow,
            _ => return Err((18, 0)),
        };
        if self.uncertain {
            return Err((21, 0));
        }
        let (guard, mut at) = self.lock(true)?;
        let (_, current) = self.store.read_versioned().map_err(|_| (10, 0))?;
        if revision(&current)? != expected {
            return Err((19, 0));
        }
        let mut doc = match self.staged.take() {
            Some((r, doc)) if r == expected => doc,
            _ if at == 0 => Ledger::default(),
            _ => store(&self.file).suppose("", "").map_err(|_| (10, 0))?,
        };
        drop(guard);
        let mut req = Request {
            mode,
            expected: Some(expected),
            extended: false,
            events: vec![],
        };
        let mut batch = Batch::default();
        let result = flow.drive(inputs, |evt| {
            let i = req.events.len();
            if valid(evt, false) {
                self.scope.permit(evt, mode, i)?;
            }
            req.events.push(evt);
            batch.push(&mut doc, evt, false, &self.scope, &mut at)?;
            let r = batch.observe(&doc, &req, i);
            batch.preview.push(r);
            Ok(r)
        })?;
        doc.settle();
        let mut reply = if mode == 1 || batch.count == 0 {
            self.response(mode, expected, batch.debit, batch.count, batch.preview)
        } else {
            self.finish(&req, batch, doc, &current)?
        };
        if flow.view() == 2 {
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
