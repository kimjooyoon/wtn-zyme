pub(crate) struct Stream {
    seal: String,
    rows: Vec<(Value, Item)>,
    modern: bool,
    batch: bool,
    repeat: bool,
    width: usize,
    budget: usize,
    window: usize,
    at: usize,
}

impl Stream {
    fn bind(host: &Value, data: &Value, expected: &Value) -> R<Self> {
        let [exe, role, modern, approved, budget] = list(host)? else {
            return Err((27, 0));
        };
        let (data, decision) = if data.is_null() {
            indexed(approved)?
        } else {
            (data, profile(data)?)
        };
        let scope = &data[0];
        let ids = list(expected)?;
        if *exe != scope[0]
            || *role != scope[1]
            || *modern != scope[2]
            || *approved != decision[1]
            || scope[3] != ids.len()
        {
            return Err((31, 0));
        }
        let width = n(&scope[4])? as usize;
        let repeat = scope[5] == true;
        let batch = decision[2] == 3;
        let budget = n(budget)? as usize;
        let window = if budget == 0 {
            if batch { ids.len() } else { 1 }
        } else {
            if !batch || !(width + 4..=1 << 20).contains(&budget) {
                return Err((4, 0));
            }
            1 + (budget - width - 4) / if repeat { 2 } else { width + 3 }
        };
        let mut names = std::collections::BTreeSet::new();
        let mut digests = std::collections::BTreeSet::new();
        let mut rows = Vec::with_capacity(ids.len());
        for (i, row) in ids.iter().enumerate() {
            let [id, digest, size] = list(row)? else {
                return Err((27, i));
            };
            if !pin(digest, 64) || *size != width || !names.insert(identity(id, i)?) {
                return Err((27, i));
            }
            let mut target = [0; 32];
            hex::decode_to_slice(digest.as_str().unwrap(), &mut target).map_err(|_| (27, i))?;
            if digests.insert(target) == (repeat && i > 0) {
                return Err((31, i));
            }
            rows.push((id.clone(), Item::Body(target, false)));
        }
        Ok(Self {
            seal: hash(&json!([69, 1, host, expected])),
            rows,
            modern: *modern == true,
            batch,
            repeat,
            width,
            budget,
            window,
            at: 0,
        })
    }

    fn end(&self) -> usize {
        self.rows.len().min(self.at + self.window)
    }

    fn frame(&self) -> Value {
        if self.at == self.rows.len() {
            return json!([69, self.seal, self.at, null]);
        }
        let (name, args) = if self.batch {
            let mut args = json!({"ids":self.rows[self.at..self.end()].iter().map(|r|&r.0).collect::<Vec<_>>()});
            if self.repeat {
                args["same_text"] = true.into();
            }
            if self.budget != 0 {
                args["max_bytes"] = self.budget.into();
            }
            ("reads", args)
        } else {
            ("read", json!({"id":self.rows[self.at].0}))
        };
        let mut meta = json!({"io.github.kimjooyoon/structuredOnly":true});
        if self.modern {
            meta["io.modelcontextprotocol/protocolVersion"] = "2026-07-28".into();
            meta["io.modelcontextprotocol/clientCapabilities"] = json!({});
        }
        json!([69,self.seal,self.at,{"jsonrpc":"2.0","id":self.at+1,"method":"tools/call","params":{"name":name,"arguments":args,"_meta":meta}}])
    }

    fn observe(&mut self, key: &Value, reply: &Value) -> R<()> {
        let start = self.at;
        let fail = (31, start);
        let result = &reply["result"];
        let page = &result["structuredContent"];
        if *key != self.seal
            || reply["id"] != start + 1
            || reply["jsonrpc"] != "2.0"
            || reply.get("error").is_some()
            || result.get("isError").is_some_and(|v| v != false)
            || result
                .get("content")
                .is_none_or(|v| v.as_array().is_none_or(|a| !a.is_empty()))
            || (self.modern && result["resultType"] != "complete")
            || (!self.modern && result.get("resultType").is_some())
            || page.get("revision").is_some()
        {
            return Err(fail);
        }
        let cells = if self.batch {
            let items = list(&page["items"])?;
            let count = items.len();
            let requested = self.end() - start;
            if count == 0
                || count > requested
                || page.get("value").is_some()
                || (self.budget == 0 && (count != requested || page.get("next_index").is_some()))
                || (self.budget != 0
                    && (page.get("next_index").is_none()
                        || (count == requested && !page["next_index"].is_null())
                        || (count < requested && page["next_index"] != count)
                        || serde_json::to_vec(&page["items"]).map_err(|_| fail)?.len()
                            > self.budget))
            {
                return Err(fail);
            }
            items
        } else {
            if page.get("items").is_some() || page.get("next_index").is_some() {
                return Err(fail);
            }
            std::slice::from_ref(&page["value"])
        };
        let mut bytes = 0;
        let mut decoded = Vec::with_capacity(cells.len());
        for (i, cell) in cells.iter().enumerate() {
            let j = start + i;
            let (id, want) = &self.rows[j];
            if cell.as_str().is_some_and(|s| s.len() != self.width) {
                return Err((31, j));
            }
            let value = decode(cells, i, id, &decoded, &mut bytes).map_err(|(e, _)| (e, j))?;
            if value != *want {
                return Err((31, j));
            }
            decoded.push(value);
        }
        self.at += cells.len();
        Ok(())
    }

    pub(crate) fn step(state: &mut Option<Box<Self>>, args: &[Value]) -> R<Value> {
        let s = match (state.take(), args) {
            (None, [host, data, expected]) => Box::new(Self::bind(host, data, expected)?),
            (Some(mut s), [key, reply]) => {
                s.observe(key, reply)?;
                s
            }
            _ => return Err((31, 0)),
        };
        let frame = s.frame();
        if s.at < s.rows.len() {
            *state = Some(s);
        }
        Ok(frame)
    }
}
