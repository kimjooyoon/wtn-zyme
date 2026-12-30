use super::{Context, Record};
use crate::R;
use serde_json::{Value, json};
use std::{io, sync::LazyLock};

#[derive(Default)]
struct Weight(u64);

impl io::Write for Weight {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.0 += bytes.len() as u64
            + bytes.iter().filter(|&&b| matches!(b, b'"' | b'\\')).count() as u64;
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

fn weight(value: &Value) -> u64 {
    let mut dst = Weight::default();
    serde_json::to_writer(&mut dst, value).unwrap();
    dst.0
}

fn cost(value: &Value) -> u64 {
    weight(value) + 7
}

pub(super) struct Reply {
    pub(super) value: Value,
    pub(super) charge: u64,
}

impl Reply {
    pub(super) fn measure(value: Value) -> Self {
        Self {
            charge: cost(&value),
            value,
        }
    }
}

impl Context {
    pub(super) fn page(&self, r: &Record, start: usize, take: usize, cap: u64) -> R<Reply> {
        let n = r.len();
        if start > n {
            return Err((25, start));
        }
        static HEADERS: LazyLock<[u64; 3]> = LazyLock::new(|| {
            let mut v = json!({"ref":0,"n":0,"left":0});
            let meta = cost(&v);
            v["data"] = Value::Array(Vec::new());
            let base = cost(&v);
            v["next"] = json!({"get":0,"from":0});
            [meta, base, cost(&v)]
        });
        let id_extra = u64::from(r.id.max(1).ilog10());
        let left_extra = self.left.max(1).ilog10();
        let extra = id_extra + u64::from(n.max(1).ilog10()) + u64::from(left_extra);
        let mut value = json!({"ref":r.id,"n":n,"left":self.left});
        if take == 0 {
            return Ok(Reply {
                value,
                charge: HEADERS[0] + extra,
            });
        }
        let base = HEADERS[1] + extra;
        if start == n {
            value["data"] = Value::Array(Vec::new());
            return Ok(Reply {
                value,
                charge: base,
            });
        }
        let end = (start + take).min(n);
        let with_cursor = HEADERS[2] + extra + id_extra;
        let mut selected = 0;
        let mut stop = start;
        let mut body = 0;
        let mut need = 0;
        let mut data = Vec::new();
        for i in start..end {
            let row = r.row(i).ok_or((25, i))?;
            let after = i + 1;
            body += u64::from(i != start) + weight(&row);
            let charge = body
                + if after == n {
                    base
                } else {
                    with_cursor + u64::from(after.ilog10())
                };
            if i == start {
                need = charge;
            }
            if charge <= cap {
                stop = after;
                selected = charge;
            } else if end < n || base + body > cap {
                break;
            }
            if let std::borrow::Cow::Owned(edge) = row {
                data.push(edge);
            }
        }
        if stop == start {
            let need = need + u64::from(super::WINDOW.ilog10() - left_extra);
            if need > super::MAX {
                return Ok(Reply::measure(
                    json!({"next":{"get":r.id,"from":start,"at":0},"left":self.left}),
                ));
            }
            return Ok(Reply::measure(
                json!({"next":{"get":r.id,"from":start,"tokens":need},"left":self.left}),
            ));
        }
        value["data"] = Value::Array(if data.is_empty() {
            r.rows[start..stop].to_vec()
        } else {
            data.truncate(stop - start);
            data
        });
        if stop < n {
            value["next"] = json!({"get":r.id,"from":stop});
        }
        Ok(Reply {
            value,
            charge: selected,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agent::context::Retained;

    fn wire(v: &Value) -> u64 {
        serde_json::to_vec(&v.to_string()).unwrap().len() as u64 + 5
    }

    #[test]
    fn scan_matches_all_serialized_prefixes() {
        let mut recovered = 0;
        for (id, left) in [(1, 999), (99, 10000), (u32::MAX, 1 << 24)] {
            let ctx = Context {
                left,
                ..Context::default()
            };
            for n in [0, 1, 2, 9, 10, 11, 64, 65, 100, 101, 1000, 1001, 4096] {
                let rows = (0..n)
                    .map(|i| match i % 5 {
                        0 => json!({"k\"\\\n":[i,["\u{0}\u{1f}\u{1f680}\u{ac00}","\"\\\r\t"]]}),
                        1 => json!([false,{"x":-1.25e-3}]),
                        2 => Value::Null,
                        3 => json!(i),
                        _ => json!("1234567890"),
                    })
                    .collect();
                let r = Record::new(id, rows, Retained::Data);
                assert_eq!(ctx.page(&r, n + 1, 64, 4096).err(), Some((25, n + 1)));
                for start in [0, n.saturating_sub(5), n] {
                    let header = json!({"ref":id,"n":n,"left":left});
                    let meta = ctx.page(&r, start, 0, 112).unwrap();
                    assert_eq!((meta.charge, meta.value), (wire(&header), header));
                    for take in [1, 3, 64] {
                        let candidates: Vec<_> = (start..(start + take).min(n))
                            .map(|i| {
                                let mut v =
                                    json!({"ref":id,"n":n,"left":left,"data":&r.rows[start..=i]});
                                if i + 1 < n {
                                    v["next"] = json!({"get":id,"from":i+1});
                                }
                                (wire(&v), v)
                            })
                            .collect();
                        let mut limits = vec![112, 384, 4096];
                        for (cost, _) in &candidates {
                            limits.extend([cost - 1, *cost, cost + 1]);
                        }
                        for cap in limits {
                            let reply = ctx.page(&r, start, take, cap).unwrap();
                            assert_eq!(reply.charge, wire(&reply.value));
                            if let Some((_, v)) =
                                candidates.iter().rev().find(|(cost, _)| *cost <= cap)
                            {
                                assert_eq!(&reply.value, v);
                                if candidates.last().unwrap().1 == *v
                                    && candidates.iter().any(|(cost, _)| *cost > cap)
                                {
                                    recovered += 1;
                                }
                            } else if start == n {
                                assert_eq!(
                                    reply.value,
                                    json!({"ref":id,"n":n,"left":left,"data":[]})
                                );
                            } else {
                                let mut first = candidates[0].1.clone();
                                first["left"] = json!(1 << 24);
                                assert_eq!(
                                    reply.value,
                                    json!({"next":{"get":id,"from":start,"tokens":wire(&first)},"left":left})
                                );
                            }
                        }
                    }
                }
            }
        }
        assert!(recovered > 0);
    }
}
