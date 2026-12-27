use super::{Agent, R, Value};
use crate::book::fused::{self, Prepared};

impl Agent {
    pub fn prepare_commit(&self, request: &Value) -> R<Prepared> {
        let [op, args @ .., limit] = request.as_array().ok_or((27, 0))?.as_slice() else {
            return Err((27, 0));
        };
        if op != 64 || limit != 0 {
            return Err((27, 0));
        }
        fused::prepare(args, &self.bank)
    }
}
