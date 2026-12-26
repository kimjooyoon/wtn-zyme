use crate::{Plan, R, compile, frontier};
use serde_json::{Value, json};

#[derive(Default)]
pub struct Session {
    epoch: u64,
    plan: Option<Plan>,
    children: Vec<Option<Vec<u8>>>,
}

fn bytes(v: &Value) -> R<Vec<u8>> {
    let a = v.as_array().ok_or((13, 0))?;
    if a.len() > crate::LIMIT {
        return Err((4, crate::LIMIT));
    }
    a.iter()
        .enumerate()
        .map(|(i, x)| x.as_u64().and_then(|n| u8::try_from(n).ok()).ok_or((13, i)))
        .collect()
}
impl Session {
    fn load(&mut self, src: &[u8]) -> R<Value> {
        let plan = compile(src)?;
        self.epoch = self.epoch.checked_add(1).ok_or((4, 0))?;
        self.children.clear();
        let result = json!([0, self.epoch, plan.reads()]);
        self.plan = Some(plan);
        Ok(result)
    }
    pub fn request(&mut self, frame: &Value) -> R<Value> {
        let args = frame.as_array().ok_or((12, 0))?;
        match args.as_slice() {
            [op, src] if op == 0 => self.load(&bytes(src)?),
            [op, src] if op == 3 => Ok(json!([3, frontier(&bytes(src)?)?])),
            [op, epoch, arg] if op == 1 || op == 2 => {
                if epoch.as_u64() != Some(self.epoch) {
                    return Err((14, 0));
                }
                let plan = self.plan.as_ref().ok_or((14, 0))?;
                if op == 1 {
                    let outputs = plan.eval(arg.as_array().ok_or((9, 0))?)?;
                    let children = outputs
                        .iter()
                        .map(|v| {
                            if v[0] == 1 {
                                bytes(&v[1]).map(Some)
                            } else {
                                Ok(None)
                            }
                        })
                        .collect::<R<Vec<_>>>()?;
                    self.epoch = self.epoch.checked_add(1).ok_or((4, 0))?;
                    self.children = children;
                    Ok(Value::Array(vec![
                        1.into(),
                        self.epoch.into(),
                        Value::Array(outputs),
                    ]))
                } else {
                    let k = arg
                        .as_u64()
                        .and_then(|n| usize::try_from(n).ok())
                        .ok_or((15, 0))?;
                    let src = self
                        .children
                        .get(k)
                        .and_then(Option::as_ref)
                        .ok_or((15, k))?
                        .clone();
                    self.load(&src)
                }
            }
            _ => Err((12, 0)),
        }
    }
}
