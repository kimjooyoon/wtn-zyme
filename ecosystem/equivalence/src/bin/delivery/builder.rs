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
