use super::{
    Digest, Result, Sha256, io,
    lowering::{SAMPLES, WARM},
    meter,
};
use serde_json::{Value, json};
use std::{hint::black_box, time::Instant};
use wtn_zyme::book::fused::snapshot::{native, stage};

struct Calls {
    prepare: Vec<u8>,
    commit: Vec<u8>,
    read: [String; 2],
    write: [String; 2],
}

fn args(v: &Value) -> Result<[String; 2]> {
    Ok([
        v[1].as_str().ok_or("stage_tag")?.to_owned(),
        v[2].as_u64().ok_or("stage_size")?.to_string(),
    ])
}

impl Calls {
    fn new(input: &[u8]) -> Result<Self> {
        let at = input.iter().position(|&v| v == 10).ok_or("stage_row")?;
        let mut q: Value = serde_json::from_slice(&input[..at])?;
        if q.as_array().is_none_or(|row| row.len() != 10) || q[0] != 64 || q[1] != 143 || q[9] != 0
        {
            return Err("stage_quote".into());
        }
        let n = usize::try_from(q[6].as_u64().ok_or("stage_text")?)?;
        let (body, tail) = input[at + 1..].split_at_checked(n).ok_or("stage_end")?;
        let mut grants = tail.split(|&v| v == 10);
        let mut next = || -> Result<Value> {
            Ok(serde_json::from_slice(grants.next().ok_or("stage_grant")?)?)
        };
        let read = args(&next()?)?;
        let write = args(&next()?)?;
        let encode = |q: &Value| [format!("{q}\n").as_bytes(), body].concat();
        q[6] = Value::Null;
        let prepare = encode(&q);
        q[1] = json!(142);
        q[7] = json!(0);
        q.as_array_mut().ok_or("stage_quote")?.truncate(8);
        let commit = encode(&q);
        Ok(Self {
            prepare,
            commit,
            read,
            write,
        })
    }

    fn prior(&self, out: &mut Vec<u8>) -> Result<()> {
        native("143", &[], &self.prepare[..], &mut *out).map_err(|_| "stage_prior_quote")?;
        native("143", &self.read, &self.prepare[..], &mut *out).map_err(|_| "stage_prior_read")?;
        native("142", &self.write, &self.commit[..], out).map_err(|_| "stage_prior_write")?;
        Ok(())
    }
}

pub(super) fn compare(bytes: &[u8]) -> Result<()> {
    let prior = Calls::new(bytes)?;
    let mut expected = vec![];
    prior.prior(&mut expected)?;
    let mut rows = Vec::with_capacity(SAMPLES as usize);
    let point = |next: bool| -> Result<[u64; 2]> {
        let base = meter::reset();
        let start = Instant::now();
        let mut out = Vec::with_capacity(expected.len());
        if next {
            stage::serve(black_box(bytes), &mut out).map_err(|_| "stage_serve")?
        } else {
            black_box(&prior).prior(&mut out)?
        }
        let ns = u64::try_from(start.elapsed().as_nanos())?;
        let peak = u64::try_from(meter::peak(base))?;
        if out != expected || ns == 0 || peak < expected.len() as u64 {
            return Err("stage_measure".into());
        }
        drop(out);
        if meter::reset() != base {
            return Err("stage_retain".into());
        }
        Ok([ns, peak])
    };
    for i in 0..WARM + SAMPLES {
        let order = (i + WARM) % 2;
        let (a, b) = if order == 0 {
            (point(false)?, point(true)?)
        } else {
            let b = point(true)?;
            (point(false)?, b)
        };
        if i >= WARM {
            rows.push([i - WARM, order, a[0], a[1], b[0], b[1]])
        }
    }
    let receipt = json!([
        hex::encode(Sha256::digest(bytes)),
        hex::encode(Sha256::digest(&expected)),
        rows
    ]);
    serde_json::to_writer(io::stdout().lock(), &receipt)?;
    Ok(())
}
