impl Context {
    fn template(&self, key: &Value) -> R<Value> {
        if let Some(name) = key.as_str() {
            let row = index::named(name).ok_or((36, 0))?;
            return Ok(row[2].clone());
        }
        if key.is_u64() {
            let Retained::Task(spec) = &self.record(key)?.retained else {
                return Err((36, 0));
            };
            return Ok((**spec).clone());
        }
        if !key.is_array() || serde_json::to_vec(key).unwrap().len() > 16384 {
            return Err((27, 1));
        }
        Ok(key.clone())
    }

    fn execute_task(&self, id: u32, key: &Value, params: &Value, scope: &[Value]) -> R<Answer> {
        let spec = self.template(key)?;
        let [version, arity, nodes, roots] = array(&spec, 0)? else {
            return Err((27, 0));
        };
        let args = array(params, 2)?;
        let nodes = array(nodes, 0)?;
        let roots = array(roots, 0)?;
        if version != 1
            || number(arity)? != args.len()
            || args.len() > 16
            || !(1..=24).contains(&nodes.len())
            || !(1..=32).contains(&roots.len())
        {
            return Err((27, 0));
        }
        let mut required = scope.iter();
        for (slot, arg) in args.iter().enumerate() {
            if let Some(fields) = reference(arg, "2")? {
                let Some(grant) = required.next() else {
                    return Err((36, slot));
                };
                if fields.len() < 2 || fields.len() > 14 || grant != &json!([slot, fields]) {
                    return Err((36, slot));
                }
            }
        }
        if required.next().is_some() {
            return Err((36, args.len()));
        }
        use std::borrow::Cow;
        let mut inputs=Vec::with_capacity(args.len());
        let mut results=Vec::with_capacity(nodes.len());
        let mut scratch=Vec::new();
        let mut b = Build {
            used_inputs: BTreeSet::new(),
            used_nodes: BTreeSet::new(),
            budget: 1 << 20,
            pending: Pending::default(),
        };
        if key.is_u64() {
            b.pending.parents.insert(number(key)? as u32);
        }
        b.pending
            .edges
            .push(json!(["plan", hash(&spec), nodes.len(), roots.len()]));
        for (slot, v) in args.iter().enumerate() {
            let value = if let Some([parent, row, fields @ ..]) = reference(v, "2")? {
                let rec = self.record(parent)?;
                let val = rec.row(number(row)?).ok_or((25, slot))?;
                b.pending.parents.insert(rec.id);
                b.pending
                    .edges
                    .push(json!(["ref", slot, parent, row, fields]));
                match val {
                    Cow::Borrowed(v) => Cow::Borrowed(path(v, fields)?),
                    Cow::Owned(v) if fields.is_empty() => Cow::Owned(v),
                    Cow::Owned(v) => Cow::Owned(path(&v, fields)?.clone()),
                }
            } else if reference(v, "2")?.is_some() {
                return Err((27, slot));
            } else {
                Cow::Borrowed(v)
            };
            b.pending.edges.push(json!(["arg", slot, hash(&value)]));
            inputs.push(value);
        }
        for (index, expr) in nodes.iter().enumerate() {
            let (op, fields) = array(expr, index)?.split_first().ok_or((27, index))?;
            if fields.len() > 12 || !(op.is_u64() || op.as_str().is_some_and(|s| s.len() <= 16)) {
                return Err((27, index));
            }
            let (frame,key)=b.bind(Ports{inputs:&inputs,results:&results},op,fields,&mut scratch)?;
            let hit = b
                .pending
                .novel
                .iter()
                .chain(self.history.cache.iter())
                .find(|m| m.key == key);
            let (value, digest) = if let Some(memo) = hit {
                if memo.owner != id {
                    b.pending.parents.insert(memo.owner);
                }
                b.pending.reused += 1;
                b.pending
                    .edges
                    .push(json!(["reuse", index, memo.owner, memo.node]));
                (memo.value.clone(), memo.digest.clone())
            } else {
                let value = Arc::new(ops::run(&frame).map_err(|(c, _)| (c, index))?);
                scratch.clear();
                serde_json::to_writer(&mut scratch,&*value).unwrap();
                let bytes = scratch.len();
                b.budget = b.budget.checked_sub(bytes).ok_or((4, index))?;
                let digest = hex::encode(Sha256::digest(&scratch));
                b.pending.novel.push(Memo {
                    key: key.clone(),
                    value: value.clone(),
                    digest: digest.clone(),
                    bytes,
                    owner: id,
                    node: index,
                });
                (value, digest)
            };
            b.pending.count += 1;
            b.pending
                .edges
                .push(json!(["step", index, op, key, digest]));
            results.push(value);
        }
        let ports=Ports{inputs:&inputs,results:&results};
        let mut rows = Vec::new();
        for (slot, root) in roots.iter().enumerate() {
            if let Some([tag, arg]) = root.as_array().map(Vec::as_slice)
                && tag == "spread"
            {
                let values = b.output(ports,arg,slot)?;
                let Value::Array(values) = values else {
                    return Err((27, slot));
                };
                rows.extend(values);
            } else {
                rows.push(b.output(ports,root,slot)?);
            }
        }
        if b.used_nodes.len() != nodes.len() || b.used_inputs.len() != args.len() {
            return Err((36, nodes.len()));
        }
        Ok((rows, Retained::Task(Box::new(spec)), b.pending))
    }

    pub(super) fn task(&self, q: &Value, id: u32) -> R<Answer> {
        if q.get("ref").is_some() {
            return Err((27, 0));
        }
        let args = if let Some(v) = q.get("args") {
            array(v, 0)?
        } else {
            &[]
        };
        let calls = &self.history.calls;
        let rows = match args {
            [op, tasks] if op == "batch" => {
                let mut result = bundle::bundle(tasks)?;
                let unique = number(&result[1])?;
                let data = result[2].as_array_mut().ok_or((27, 0))?;
                let len = data.len();
                data.insert(0,json!([71,len,unique]));
                return Ok((std::mem::take(data), Retained::Lookup, Pending {
                    count:len,reused:len-unique,edges:vec![json!(["batch",id,71,len,unique])],
                    ..Pending::default()
                }));
            }
            [op, rest @ ..] if op == "claim" => {
                let profile = self.profile.as_deref().ok_or((28, 0))?;
                let (data, edge) = profile.read(rest)?;
                return Ok((data, Retained::Data, Pending {
                    count:1, reused:1, edges:vec![edge], ..Pending::default()
                }));
            }
            [op, rest @ ..] if op == "reuse" => return self.reuse(q, id, rest),
            [op] if op == "trial" => array(&catalog()["trial"], 0)?.to_vec(),
            [op] if op == "feedback" => calls.iter().filter_map(|c| c.feedback.clone()).collect(),
            [op] if op == "tally" => {
                let choices = array(&catalog()["capabilities"], 0)?;
                let mut counts = vec![0usize; choices.len()];
                let mut total = 0usize;
                let mut none = 0usize;
                for report in calls.iter().filter_map(|c| c.feedback.as_ref()) {
                    if report[3] == 0 {
                        none += 1
                    } else {
                        let slot = choices
                            .iter()
                            .position(|v| v == &report[3])
                            .ok_or((31, 0))?;
                        counts[slot] += 1;
                    }
                    total += 1;
                }
                vec![json!([
                    "session",
                    hash(&json!([catalog()["verdicts"], choices, 0])),
                    total,
                    none,
                    choices,
                    counts
                ])]
            }
            [op, which, rest @ ..] if op == "next" || op == "feedback" => {
                let rec = self.record(which)?;
                let Retained::Task(plan) = &rec.retained else {
                    return Err((36, 0));
                };
                let name = array(&catalog()["catalog"], 0)?
                    .iter()
                    .find(|r| r[2] == **plan)
                    .map(|r| &r[0])
                    .ok_or((36, 0))?;
                let call = calls.iter().find(|c| c.id == rec.id).ok_or((36, 0))?;
                let missing = call.delivered.iter().position(|b| !*b);
                if op == "next" && rest.is_empty() {
                    if let Some(report) = &call.feedback
                        && report[3] == 0
                    {
                        vec![json!(["done", rec.id])]
                    } else if let Some(report) = &call.feedback {
                        vec![json!({"call":"find","args":["show",report[3]]})]
                    } else if let Some(from) = missing {
                        vec![rec.resume(from)]
                    } else {
                        vec![json!([
                            "feedback",
                            rec.id,
                            catalog()["verdicts"],
                            catalog()["capabilities"],
                            [0, "none", 2]
                        ])]
                    }
                } else if op == "feedback"
                    && let [verdict, capability] = rest
                {
                    if missing.is_some()
                        || !array(&catalog()["verdicts"], 0)?.contains(verdict)
                        || !(capability.as_u64() == Some(0)
                            || array(&catalog()["capabilities"], 0)?.contains(capability))
                        || super::count(q, "take", 12, 64)? == 0
                    {
                        return Err((36, 0));
                    }
                    let report = json!([
                        if capability == 0 { 2 } else { 1 },
                        name,
                        verdict,
                        capability
                    ]);
                    if let Some(previous) = &call.feedback {
                        if *previous != report {
                            return Err((31, 0));
                        }
                        vec![report]
                    } else {
                        return Ok((
                            vec![report.clone()],
                            Retained::Lookup,
                            Pending {
                                feedback: Some((rec.id, report)),
                                ..Pending::default()
                            },
                        ));
                    }
                } else {
                    return Err((27, 0));
                }
            }
            [op, key, params] if op == "run" => return self.execute_task(id, key, params, &[]),
            [op, key, params, scope] if op == "scoped" => {
                return self.execute_task(id, key, params, array(scope, 3)?);
            }
            [op, query] if op == "match" => index::candidates(query)?,
            [op, key] if op == "needs" => {
                let spec = self.template(key)?;
                let arity = number(&spec[1])?;
                if arity > 16 {
                    return Err((4, 0));
                }
                let existing = index::same(&spec);
                let names = existing.map(|r| &r[1]);
                let mut rows = vec![json!(["plan", hash(&spec), arity, "pure"])];
                for slot in 0..arity {
                    let mut ports = vec![];
                    for (i, node) in array(&spec[2], 2)?.iter().enumerate() {
                        for (j, arg) in array(node, i)?.iter().skip(1).enumerate() {
                            if let Some((n, tail)) =
                                reference(arg, "1")?.and_then(|r| r.split_first())
                                && number(n)? == slot
                            {
                                ports.push(json!([i, j, tail]));
                            }
                        }
                    }
                    if ports.is_empty() {
                        return Err((36, slot));
                    }
                    rows.push(json!(["require", slot, names.map(|n| &n[slot]), ports]));
                }
                if key.is_array() {
                    if let Some(row) = existing {
                        rows.push(index::hit(row, "exact_plan"));
                    } else if let Some(matches)=index::similar(&spec) {
                        rows.extend(matches.into_iter().take(4));
                    }
                }
                rows
            }
            [op, key] if op == "show" => vec![self.template(key)?],
            [op, which] if op == "edges" => calls
                .iter()
                .find(|c| which == c.id)
                .ok_or((36, 0))?
                .edges
                .clone(),
            [op, which] if op == "links" => {
                let target = u32::try_from(number(which)?).map_err(|_| (27, 0))?;
                let mut links = vec![];
                for c in calls {
                    for &p in &c.parents {
                        if p == target || c.id == target {
                            links.push(json!([c.id, "uses", p]))
                        }
                    }
                }
                links
            }
            [op] if op == "recent" => calls
                .iter()
                .rev()
                .map(|c| json!([c.id, c.name, c.count, c.reused, c.parents]))
                .collect(),
            [op] if op == "schema" => array(&catalog()["schema"], 0)?.to_vec(),
            [] => self.history.task_start(),
            [op] if op == "catalog" => {
                array(&catalog()["catalog"], 0)?
                    .iter()
                    .map(|row| json!([row[0], row[1], row[2][2].as_array().unwrap().len()]))
                    .collect()
            }
            _ => return Err((27, 0)),
        };
        Ok((rows, Retained::Lookup, Pending::default()))
    }
}
