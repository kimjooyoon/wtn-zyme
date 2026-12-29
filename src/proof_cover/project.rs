use super::{ReplayCover, Slot, Value};
use serde::{Serialize, Serializer, ser::SerializeMap};
use std::{collections::HashMap, io};

fn reproduced(items: &[Value]) -> bool {
    !items.is_empty() && items.iter().all(|v| v["result"] == "reproduced")
}

fn header(page: &Value, count: usize, base: &Value) -> Option<()> {
    let items = page["items"].as_array()?;
    if items.len() < count
        || page["reproduced"] != reproduced(items)
        || !page["retracted"].is_boolean()
        || !page["environment"].is_string()
        || !matches!(page["body"].as_str(), Some("same" | "missing" | "tampered"))
        || page.get("access").is_some() != items[..count].iter().any(|v| v["result"] == "withheld")
        || items[count..].iter().any(|x| {
            x["result"] != "missing"
                || x.get("local_passes") != Some(&Value::Null)
                || x.get("policy") != Some(&Value::Null)
                || !x["check"].is_string()
                || !x["records"].is_array()
        })
    {
        return None;
    }
    if !std::ptr::eq(page, base)
        && (items[count..] != base["items"].as_array()?.get(count..)?[..]
            || page.as_object()?.len() != base.as_object()?.len()
            || page.as_object()?.iter().any(|(k, v)| {
                !matches!(k.as_str(), "items" | "reproduced") && base.get(k) != Some(v)
            }))
    {
        return None;
    }
    Some(())
}

fn item(c: &Value, answer: &Value) -> bool {
    let policy = c["policy"].as_str().unwrap_or("tested");
    let pass = &answer["local_passes"];
    let run = match answer["result"].as_str() {
        Some("reproduced" | "unrecorded" | "differs") => true,
        Some("missing" | "withheld" | "unsupported" | "tampered") => false,
        _ => return false,
    };
    answer["name"] == c["name"]
        && answer["policy"] == policy
        && answer["key"].is_string()
        && answer["records"].is_array()
        && answer.get("local_passes").is_some()
        && if run {
            pass.is_boolean() && answer["scope"].is_string() && answer["run"].is_string()
        } else {
            pass.is_null()
                && answer.get("scope") == Some(&Value::Null)
                && answer.get("run") == Some(&Value::Null)
        }
}

struct Items<'a> {
    head: &'a [Slot],
    pages: &'a [(&'a Value, Value)],
    tail: &'a [Value],
}
impl Items<'_> {
    fn iter(&self) -> impl Iterator<Item = &Value> {
        self.head
            .iter()
            .map(|&(i, j)| &self.pages[i as usize].1["items"][j as usize])
            .chain(self.tail)
    }
}
impl Serialize for Items<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_seq(self.iter())
    }
}

struct Page<'a> {
    base: &'a serde_json::Map<String, Value>,
    items: Items<'a>,
}
impl Serialize for Page<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut map = serializer.serialize_map(Some(self.base.len()))?;
        for (k, v) in self.base {
            match k.as_str() {
                "items" => map.serialize_entry(k, &self.items)?,
                "reproduced" => {
                    map.serialize_entry(k, &self.items.iter().all(|v| v["result"] == "reproduced"))?
                }
                _ => map.serialize_entry(k, v)?,
            }
        }
        map.end()
    }
}

struct Frame {
    bytes: Vec<u8>,
    budget: usize,
}
impl io::Write for Frame {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        if buf.len() > self.budget - self.bytes.len() {
            return Err(io::ErrorKind::WriteZero.into());
        }
        self.bytes.extend_from_slice(buf);
        Ok(buf.len())
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl ReplayCover<'_> {
    pub fn project(
        &self,
        live: &Value,
        pin: &str,
        observed: &[(&Value, Value)],
        budget: usize,
    ) -> Option<Vec<u8>> {
        let owners = self.owners(live)?;
        if self.seal != pin || observed.len() != owners.len() || budget > 8 << 20 {
            return None;
        }
        let first = &observed.first()?.1;
        let mut checked = HashMap::new();
        let n = self.slots[0].len();
        for (&index, (request, v)) in owners.iter().zip(observed) {
            if self.rows[index] != **request || v["id"] != request["id"] {
                return None;
            }
            header(v, n, first)?;
            for i in 0..n {
                let c = &request["conditions"][i];
                let value = &v["items"][i];
                if !item(c, value) || checked.insert(c, value).is_some_and(|other| other != value) {
                    return None;
                }
            }
        }
        let base = first.as_object()?;
        let tail = first["items"].as_array()?.get(n..)?;
        let mut frame = Frame {
            bytes: Vec::new(),
            budget,
        };
        let mut output = serde_json::Serializer::new(&mut frame);
        output
            .collect_seq(self.slots.iter().map(|head| Page {
                base,
                items: Items {
                    head,
                    pages: observed,
                    tail,
                },
            }))
            .ok()?;
        Some(frame.bytes)
    }
}
