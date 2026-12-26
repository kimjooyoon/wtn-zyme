mod host {
    include!("then.rs");
    use lines::Document as _;
    use wtn_zyme::Kernel;

    const CONFIG: &[u8] = include_bytes!("../../delivery.json");
    type R<T> = Result<T, Fault>;
    type Receipt = Result<String, String>;
    type Template = (u8, u8, Vec<u8>, Value, [u8; 32]);
    type TextPair = (String, String);

    struct Wire<'a>(&'a [u8]);

    impl<'a> Wire<'a> {
        fn take(&mut self, n: usize) -> R<&'a [u8]> {
            let (body, rest) = self.0.split_at_checked(n).ok_or((27, self.0.len()))?;
            self.0 = rest;
            Ok(body)
        }

        fn word<const N: usize>(&mut self) -> R<[u8; N]> {
            self.take(N)?.try_into().map_err(|_| (27, 0))
        }

        fn byte(&mut self) -> R<u8> {
            Ok(self.take(1)?[0])
        }
        fn length(&mut self) -> R<usize> {
            Ok(u16::from_le_bytes(self.word()?) as usize)
        }
        fn text(&mut self) -> R<&'a str> {
            let n = self.length()?;
            std::str::from_utf8(self.take(n)?).map_err(|_| (27, n))
        }
        fn name(&mut self, cap: usize) -> R<&'a str> {
            let name = self.text()?;
            if name.is_empty() || lines::events::name(name, cap).is_err() {
                return Err((27, cap));
            }
            Ok(name)
        }
    }

    enum StepData<'a> {
        Add(String),
        Read(&'static str, String),
        Refused(String),
        Want {
            id: &'a str,
            rules: &'a str,
            any: bool,
            statements: String,
        },
        Give {
            id: &'a str,
            who: &'a str,
            candidates: Vec<TextPair>,
        },
    }

    fn fragments<const N: usize>(v: &Value) -> R<[String; N]> {
        let parts: Vec<Vec<u8>> = serde_json::from_value(v.clone()).map_err(|_| (27, 0))?;
        parts
            .into_iter()
            .map(String::from_utf8)
            .collect::<Result<Vec<_>, _>>()
            .map_err(|_| (27, 0))?
            .try_into()
            .map_err(|_| (27, 0))
    }

    struct Settings {
        templates: Vec<Template>,
        guard: Vec<u8>,
        select: Vec<u8>,
        near: [String; 4],
        fallback: [String; 3],
        prove: String,
    }

    impl Settings {
        fn load() -> R<Self> {
            let spec: Value = serde_json::from_slice(CONFIG).map_err(|_| (27, 0))?;
            let prior: Value =
                serde_json::from_str(include_str!("../../then.json")).map_err(|_| (27, 0))?;
            let bytes = |v: &Value| -> R<Vec<u8>> {
                serde_json::from_value(v.clone()).map_err(|_| (27, 0))
            };
            let templates =
                serde_json::from_value(spec["templates"].clone()).map_err(|_| (27, 0))?;
            Ok(Self {
                templates,
                guard: bytes(&prior["code"])?,
                select: bytes(&spec["code"])?,
                near: fragments(&prior["near"])?,
                fallback: fragments(&spec["fallback"])?,
                prove: String::from_utf8(bytes(&spec["op_prove"])?).map_err(|_| (27, 0))?,
            })
        }
        fn template(&self, op: u8, v: u8) -> R<&Template> {
            self.templates
                .iter()
                .find(|t| t.0 == op && t.1 == v)
                .ok_or((26, op as usize))
        }
    }

    struct Builder<'a> {
        agent: Agent,
        wire: Wire<'a>,
        room: usize,
        expanded: usize,
    }

    impl<'a> Builder<'a> {
        fn reserve(&mut self, bytes: usize) -> R<()> {
            self.room = self.room.checked_sub(bytes).ok_or((4, bytes))?;
            Ok(())
        }

        fn emit(&mut self, t: &Template, params: Value) -> R<String> {
            let mut emitted = self
                .agent
                .request(&json!([46, lines::to_hex(&t.4), t.3, params]))?;
            let bytes: Vec<u8> = serde_json::from_value(emitted[1].take()).map_err(|_| (27, 0))?;
            self.reserve(bytes.len())?;
            let mut result = String::from_utf8(bytes).map_err(|_| (27, 0))?;
            if result.pop() != Some('\n')
                || result.lines().count() != emitted[2].as_array().ok_or((27, 0))?.len()
            {
                return Err((27, 0));
            }
            Ok(result)
        }

        fn add(&mut self, s: &Settings, op: u8) -> R<StepData<'a>> {
            let variant = self.wire.byte()?;
            let t = s.template(op, variant)?;
            let mut args = Vec::new();
            for ty in &t.2 {
                args.push(match ty {
                    0 => Value::from(u64::from_le_bytes(self.wire.word()?)),
                    1 | 2 => json!(self.wire.name(if *ty == 1 { 100 } else { 500 })?.as_bytes()),
                    3..=5 => {
                        let text = self.wire.text()?;
                        if op == 7 && text.starts_with("\0asm") {
                            return Err((26, 7));
                        }
                        json!(text.as_bytes())
                    }
                    _ => return Err((26, *ty as usize)),
                })
            }
            Ok(StepData::Add(self.emit(t, Value::Array(args))?))
        }

        fn want(&mut self, s: &Settings) -> R<StepData<'a>> {
            let id = self.wire.name(500)?;
            let who = self.wire.name(100)?;
            let reward = u64::from_le_bytes(self.wire.word()?);
            let rules = self.wire.text()?.trim_end();
            if rules.is_empty() {
                return Ok(StepData::Refused(s.fallback[0].clone()));
            }
            let any = match deals::rules_accept_dot(rules) {
                Ok(flag) => flag,
                Err(error) => return Ok(StepData::Refused(error)),
            };
            let statements = self.emit(
                s.template(48, 0)?,
                json!([id.as_bytes(), who.as_bytes(), reward, rules.as_bytes()]),
            )?;
            Ok(StepData::Want {
                id,
                rules,
                any,
                statements,
            })
        }

        fn give(&mut self, s: &Settings) -> R<StepData<'a>> {
            let id = self.wire.name(500)?;
            let who = self.wire.name(100)?;
            let n = self.wire.length()?;
            if !(1..=4096).contains(&n) {
                return Err((4, n));
            }
            self.expanded = self.expanded.checked_sub(n - 1).ok_or((4, n))?;
            let mut candidates = Vec::with_capacity(n);
            for _ in 0..n {
                let data = self.wire.text()?;
                let pair = if data.is_empty() {
                    let mut a =
                        self.emit(s.template(49, 1)?, json!([id.as_bytes(), who.as_bytes()]))?;
                    a.push(' ');
                    let b = format!("{} {id} {who} ", s.prove);
                    self.reserve(1 + b.len())?;
                    (a, b)
                } else {
                    let lines = self.emit(
                        s.template(49, 0)?,
                        json!([id.as_bytes(), who.as_bytes(), data.as_bytes()]),
                    )?;
                    let (a, b) = lines.split_once('\n').ok_or((27, 0))?;
                    (a.to_owned(), b.to_owned())
                };
                candidates.push(pair);
            }
            Ok(StepData::Give {
                id,
                who,
                candidates,
            })
        }

        fn read(&mut self, op: u8) -> R<StepData<'a>> {
            let n = self.wire.byte()?;
            if n > 64 {
                return Err((4, n as usize));
            }
            let mut fields = Vec::new();
            for _ in 0..n {
                fields.push(self.wire.name(500)?.as_bytes().to_vec())
            }
            let (verb, args) = read_args(((op - 32) as usize, fields))?;
            self.reserve(args.len() + verb.len())?;
            Ok(StepData::Read(verb, args))
        }

        fn decode(data: &'a [u8], s: &Settings) -> R<Vec<(u64, StepData<'a>)>> {
            let mut wire = Wire(data);
            let n = data.len();
            if !(48..LIMIT).contains(&n)
                || u32::from_le_bytes(wire.word()?) as usize != n - 4
                || wire.word::<4>()? != [147, 3, 3, 198]
                || u32::from_be_bytes(wire.word()?) as usize != n - 12
            {
                return Err((27, 0));
            }
            if lines::to_hex(wire.take(32)?) != deals::hash(CONFIG) {
                return Err((31, 0));
            }
            let length = u32::from_le_bytes(wire.word()?) as usize;
            if !(1..=MAX).contains(&length) || length > wire.0.len() {
                return Err((4, length));
            }
            let mut b = Self {
                agent: Agent::certified()?,
                wire,
                room: LIMIT - 1,
                expanded: MAX - length,
            };
            let mut steps = Vec::new();
            for i in 0..length {
                let tag = b.wire.byte()?;
                let op = tag & 127;
                let step = match op {
                    0..=18 => b.add(s, op)?,
                    32..=41 => b.read(op)?,
                    48 => b.want(s)?,
                    49 => b.give(s)?,
                    _ => return Err((26, i)),
                };
                steps.push((u64::from(tag >> 7), step));
            }
            if !b.wire.0.is_empty() {
                return Err((27, length));
            }
            Ok(steps)
        }
    }

    fn request(
        store: &mut Store<Ledger>,
        s: &Settings,
        id: &str,
        rules: &str,
        any: bool,
        body: &str,
    ) -> Receipt {
        let (_, second) = body.split_once('\n').ok_or_else(String::new)?;
        let (offer, proof) = second.rsplit_once(' ').ok_or_else(String::new)?;
        let doc = store.read()?;
        if !doc.knows(proof)
            && let Some(other) = doc.like(proof)
        {
            let [a, b, c, d] = &s.near;
            return Err(format!("{proof}{a}{other}{b}{proof}{c}{second}{d}"));
        }
        store.add_if(body, |state| {
            state
                .check(offer)
                .map_err(|why| format!("{}{}{}", s.fallback[1], why, s.fallback[2]))
        })?;
        let mut receipt = json!({"offered":id,"rules":rules});
        if any {
            receipt["warning"] = "a_dot_would_be_paid".into()
        }
        Ok(receipt.to_string())
    }

    fn record(out: &mut impl Write, reply: Receipt, i: usize) -> R<u64> {
        if reply.as_ref().is_err_and(|s| {
            s.starts_with("written but revision uncertain:")
                || s.starts_with("written but durability uncertain:")
        }) {
            return Err((21, i));
        }
        let success = u64::from(reply.is_ok());
        writeln!(out, "{}", lines::line(reply)).map_err(|_| (21, i))?;
        Ok(success)
    }

    fn give(
        store: &mut Store<Ledger>,
        selector: &mut Kernel<'_>,
        id: &str,
        who: &str,
        candidates: Vec<TextPair>,
        out: &mut impl Write,
        i: usize,
    ) -> R<u64> {
        let state = store.read().map_err(|_| (11, i))?.find(id);
        let mut inputs = [
            u64::from(state.is_some()),
            u64::from(state.as_ref().is_some_and(|c| c.proof.is_empty())),
            u64::from(state.as_ref().is_some_and(|c| c.phase == Phase::Offered)),
            0,
            0,
            candidates.len() as u64,
        ];
        let judged = selector.apply(&inputs)?[0] == 1;
        for (index, (claim, proof)) in candidates.into_iter().enumerate() {
            let action = if judged { claim } else { proof };
            if let Err(error) = store.read().map_err(|_| (11, i))?.check(&action) {
                record(out, Err(error), i)?;
                inputs[3] = 1;
                inputs[4] = (index + 1) as u64;
                if selector.apply(&inputs)?[1] == 0 {
                    return Ok(0);
                }
                continue;
            }
            if let Err(error) = store.add(&action) {
                return record(out, Err(error), i);
            }
            let result = if judged {
                let current = store.read().map_err(|_| (21, i))?.find(id).ok_or((21, i))?;
                json!({"given":id,"paid_on_day":Ledger::due(&current)})
            } else {
                json!({"given":id,"paid_to":who})
            };
            return record(out, Ok(result.to_string()), i);
        }
        Err((27, i))
    }

    fn deliver(data: &[u8], out: &mut impl Write) -> R<()> {
        let spec = Settings::load()?;
        let steps = Builder::decode(data, &spec)?;
        let control = compile(&spec.guard)?;
        let route = compile(&spec.select)?;
        let mut guard = control.kernel()?;
        let mut selector = route.kernel()?;
        let mut store = fresh()?;
        let mut previous = 0;
        for (i, (cond, step)) in steps.into_iter().enumerate() {
            let result = if guard.apply(&[cond, previous])?[0] == 0 {
                Err(json!({"error":"previous_call_failed"}).to_string())
            } else {
                match step {
                    StepData::Add(line) => submit(&mut store, &line, &spec.near),
                    StepData::Read(op, args) => TOOL.data(&mut store, op, &args),
                    StepData::Refused(reason) => Err(reason),
                    StepData::Want {
                        id,
                        rules,
                        any,
                        statements,
                    } => request(&mut store, &spec, id, rules, any, &statements),
                    StepData::Give {
                        id,
                        who,
                        candidates,
                    } => {
                        previous = give(&mut store, &mut selector, id, who, candidates, out, i)?;
                        continue;
                    }
                }
            };
            previous = record(out, result, i)?;
        }
        out.flush().map_err(|_| (21, 0))
    }

    pub fn run() -> ExitCode {
        let args = env::args().skip(1).collect::<Vec<_>>();
        if args == ["3", "1"] {
            return main();
        }
        if args != ["3"] {
            return ExitCode::from(12);
        }
        let mut data = Vec::new();
        if io::stdin()
            .take(LIMIT as u64)
            .read_to_end(&mut data)
            .is_err()
        {
            return ExitCode::from(4);
        }
        match deliver(&data, &mut io::BufWriter::new(io::stdout().lock())) {
            Ok(()) => ExitCode::SUCCESS,
            Err((e, i)) => {
                eprintln!("[-1,{e},{i}]");
                ExitCode::FAILURE
            }
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        #[test]
        fn unknown_receipt() {
            let mut reply = Vec::new();
            for s in [
                "written but revision uncertain: refresh and reconcile",
                "written but durability uncertain: 1",
            ] {
                assert_eq!(record(&mut reply, Err(s.into()), 9), Err((21, 9)));
                assert!(reply.is_empty());
            }
            assert_eq!(
                record(
                    &mut reply,
                    Err("has written but revision uncertain: 1".into()),
                    9
                ),
                Ok(0)
            );
            assert_eq!(
                serde_json::from_slice::<Value>(&reply).unwrap()["error"],
                "refused"
            );
        }
        #[test]
        fn decision() {
            let spec = Settings::load().unwrap();
            let plan = compile(&spec.select).unwrap();
            let mut selector = plan.kernel().unwrap();
            for mask in 0..16 {
                let state: [u64; 4] = std::array::from_fn(|i| (mask >> i) & 1);
                for n in [1, 2, 4096] {
                    for at in [0, 1, n - 1, n, n + 1] {
                        let [exists, empty, offered, refused] = state;
                        let row = selector
                            .apply(&[exists, empty, offered, refused, at, n])
                            .unwrap();
                        assert_eq!(
                            row,
                            [exists & empty, u64::from(state == [1, 0, 1, 1] && at < n)]
                        );
                    }
                }
            }
        }
    }
}

fn main() -> std::process::ExitCode {
    host::run()
}
