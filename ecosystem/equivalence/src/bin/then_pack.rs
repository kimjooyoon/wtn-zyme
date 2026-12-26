#[path = "../then_codec.rs"]
mod codec;

mod host {
    include!("then.rs");
    use super::codec::{Encoder, Reader};

    type ResultOf<T> = Result<T, Fault>;

    fn space(data: &mut &[u8]) {
        while matches!(data.first(), Some(b' ' | b'\r' | b'\n' | b'\t')) {
            *data = &data[1..];
        }
    }

    fn expect(data: &mut &[u8], token: u8) -> ResultOf<()> {
        space(data);
        *data = data.strip_prefix(&[token]).ok_or((27, 0))?;
        Ok(())
    }

    fn group(
        data: &mut &[u8],
        out: &mut Encoder,
        mut emit: impl FnMut(&mut &[u8], &mut Encoder, usize) -> ResultOf<()>,
    ) -> ResultOf<usize> {
        expect(data, b',')?;
        expect(data, b'[')?;
        out.group(|target| {
            let mut count = 0;
            loop {
                space(data);
                if data.first() == Some(&b']') {
                    *data = &data[1..];
                    return Ok(count);
                }
                if count >= MAX {
                    return Err((4, 0));
                }
                if count > 0 {
                    expect(data, b',')?
                }
                emit(data, target, count)?;
                count += 1;
            }
        })
    }

    macro_rules! field {
        ($data:ident,$ty:ty) => {{
            let mut items = serde_json::Deserializer::from_slice($data).into_iter::<$ty>();
            let v = items.next().and_then(Result::ok).ok_or((27, 0))?;
            *$data = &$data[items.byte_offset()..];
            v
        }};
    }

    fn encode(mut source: &[u8]) -> ResultOf<Vec<u8>> {
        let data = &mut source;
        expect(data, b'[')?;
        if field!(data, u8) != 1 {
            return Err((4, 0));
        }
        expect(data, b',')?;
        let mut out = Encoder::new();
        out.bytes(&field!(data, Vec<u8>));
        group(data, &mut out, |s, o, _| o.block(field!(s, Block)))?;
        group(data, &mut out, |s, o, _| {
            let (op, args) = field!(s, Ask);
            o.number(op as u64);
            o.number(args.len() as u64);
            for word in args {
                o.bytes(&word)
            }
            Ok(())
        })?;
        let length = group(data, &mut out, |s, o, i| {
            let (cond, kind, id) = field!(s, Step);
            if cond > 1 || kind > 1 {
                return Err((27, i));
            }
            o.number(u64::from(id) * 4 + u64::from(kind) * 2 + u64::from(cond));
            Ok(())
        })?;
        expect(data, b']')?;
        space(data);
        if !data.is_empty() {
            return Err((27, 0));
        }
        if length == 0 {
            return Err((4, 0));
        }
        out.finish()
    }

    #[derive(Default)]
    struct Actions {
        text: String,
        ends: Vec<u32>,
    }

    impl Actions {
        fn get(&self, id: usize) -> Option<&str> {
            let end = *self.ends.get(id)? as usize;
            let start = if id == 0 {
                0
            } else {
                self.ends[id - 1] as usize
            };
            self.text.get(start..end - 1)
        }

        fn append(&mut self, raw: &[u8], offsets: &Value, i: usize) -> ResultOf<()> {
            let text = std::str::from_utf8(raw).map_err(|_| (27, i))?;
            let spans = offsets.as_array().ok_or((27, i))?;
            if !text.ends_with('\n') || spans.len() > MAX - self.ends.len() {
                return Err((4, i));
            }
            let start = self.text.len();
            let mut last: usize = 0;
            for span in spans {
                let [_, pos, len] = span.as_array().ok_or((27, i))?.as_slice() else {
                    return Err((27, i));
                };
                let len = len
                    .as_u64()
                    .and_then(|n| usize::try_from(n).ok())
                    .ok_or((27, i))?;
                let next = last.checked_add(len).ok_or((27, i))?;
                let line = raw
                    .get(last..next)
                    .and_then(|s| s.strip_suffix(b"\n"))
                    .ok_or((27, i))?;
                if pos.as_u64() != Some(last as u64) || line.is_empty() || line.contains(&b'\n') {
                    return Err((27, i));
                }
                self.ends.push((start + next) as u32);
                last = next;
            }
            if last != raw.len() {
                return Err((27, i));
            }
            self.text.push_str(text);
            Ok(())
        }
    }

    fn programs(reader: &mut Reader<'_>) -> ResultOf<Actions> {
        let count = reader.size(MAX)?;
        let mut actions = Actions::default();
        if count == 0 {
            return Ok(actions);
        }
        let mut agent = Agent::certified()?;
        let mut room = LIMIT;
        for i in 0..count {
            let (pin, program, args) = reader.block()?;
            let mut emitted = agent.request(&Value::Array(vec![
                46.into(),
                lines::to_hex(&pin).into(),
                program,
                args,
            ]))?;
            let raw: Vec<u8> = serde_json::from_value(emitted[1].take()).map_err(|_| (27, i))?;
            room = room.checked_sub(raw.len()).ok_or((4, i))?;
            actions.append(&raw, &emitted[2], i)?;
        }
        Ok(actions)
    }

    struct BatchPlan<'a> {
        code: &'a [u8],
        actions: Actions,
        reads: Vec<(&'static str, String)>,
        schedule: Reader<'a>,
        length: usize,
        near: [String; 4],
    }

    fn prepare(data: &[u8]) -> ResultOf<BatchPlan<'_>> {
        let mut reader = Reader::frame(data)?;
        let code = reader.bytes(wtn_zyme::LIMIT)?;
        let spec: Value =
            serde_json::from_str(include_str!("../../then.json")).map_err(|_| (27, 0))?;
        if spec["code"] != json!(code) {
            return Err((31, 0));
        }
        let parts: Vec<Vec<u8>> =
            serde_json::from_value(spec["near"].clone()).map_err(|_| (27, 0))?;
        let near = parts
            .into_iter()
            .map(String::from_utf8)
            .collect::<Result<Vec<_>, _>>()
            .map_err(|_| (27, 0))?
            .try_into()
            .map_err(|_| (27, 0))?;
        let actions = programs(&mut reader)?;
        let size = reader.size(MAX)?;
        let mut reads = Vec::new();
        for _ in 0..size {
            let op = reader.size(QUERIES.len() - 1)?;
            let n = reader.size(64)?;
            let mut words = Vec::with_capacity(n);
            for _ in 0..n {
                words.push(reader.bytes(500)?.to_vec())
            }
            reads.push(read_args((op, words))?);
        }
        let length = reader.size(MAX)?;
        if length == 0 {
            return Err((4, 0));
        }
        let schedule = reader;
        let mut remaining = LIMIT;
        for i in 0..length {
            let (_, kind, id) = reader.step()?;
            let size = if kind == 0 {
                actions.get(id).map(str::len)
            } else {
                reads.get(id).map(|(_, s)| s.len())
            }
            .ok_or((27, i))?;
            remaining = remaining.checked_sub(size + 1).ok_or((4, i))?;
        }
        reader.done()?;
        Ok(BatchPlan {
            code,
            actions,
            reads,
            schedule,
            length,
            near,
        })
    }

    fn evaluate(mut batch: BatchPlan<'_>, out: &mut impl Write) -> ResultOf<()> {
        let plan = compile(batch.code)?;
        let mut guard = plan.kernel()?;
        let mut store = fresh()?;
        let mut previous = 0;
        for i in 0..batch.length {
            let (cond, kind, id) = batch.schedule.step()?;
            let reply = if guard.apply(&[u64::from(cond), previous])?[0] == 0 {
                Err(json!({"error":"previous_call_failed"}).to_string())
            } else if kind == 0 {
                submit(
                    &mut store,
                    batch.actions.get(id).ok_or((27, i))?,
                    &batch.near,
                )
            } else {
                let (op, arg) = &batch.reads[id];
                TOOL.data(&mut store, op, arg)
            };
            if reply
                .as_ref()
                .is_err_and(|s| s.contains("written but") || s.contains("revision uncertain"))
            {
                return Err((21, i));
            }
            previous = u64::from(reply.is_ok());
            writeln!(out, "{}", lines::line(reply)).map_err(|_| (21, i))?;
        }
        batch.schedule.done()
    }

    fn process(mode: &str) -> ResultOf<()> {
        let mut input = Vec::new();
        io::stdin()
            .take(LIMIT as u64)
            .read_to_end(&mut input)
            .map_err(|_| (11, 0))?;
        if input.len() >= LIMIT {
            return Err((4, 0));
        }
        let mut out = io::BufWriter::new(io::stdout().lock());
        if mode == "0" {
            let result = encode(&input)?;
            drop(input);
            prepare(&result)?;
            out.write_all(&result).map_err(|_| (11, 0))?;
        } else {
            evaluate(prepare(&input)?, &mut out)?;
        }
        out.flush().map_err(|_| (21, 0))
    }

    pub fn entry() -> ExitCode {
        let args = env::args().skip(1).collect::<Vec<_>>();
        if args == ["3", "1"] {
            return main();
        }
        let [mode] = args.as_slice() else {
            return ExitCode::from(12);
        };
        if !matches!(mode.as_str(), "0" | "3") {
            return ExitCode::from(12);
        }
        match process(mode) {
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
        fn layout() {
            let case = json!([
                1,
                [10, 0, 128, 40, 10, 1, 129, 40, 42, 54],
                [],
                [[0, []], [2, [[112]]]],
                [[0, 1, 0], [1, 1, 1]]
            ]);
            let data = serde_json::to_vec(&case).unwrap();
            let result = encode(&data).unwrap();
            let spaced = format!(" \t{}\n\r", serde_json::to_string_pretty(&case).unwrap());
            assert_eq!(encode(spaced.as_bytes()).unwrap(), result);
            for end in 0..data.len() {
                assert!(encode(&data[..end]).is_err());
            }
            let mut altered = data.clone();
            for i in 0..data.len() {
                if matches!(data[i], b',' | b'[' | b']') {
                    altered[i] = b' ';
                    assert!(encode(&altered).is_err());
                    altered[i] = data[i];
                }
            }
        }

        #[test]
        fn spans() {
            let mut actions = Actions::default();
            actions
                .append(b"day\nseason\n", &json!([[0, 0, 4], [1, 4, 7]]), 0)
                .unwrap();
            actions
                .append("deposit 나 7\n".as_bytes(), &json!([[2, 0, 14]]), 1)
                .unwrap();
            assert_eq!(actions.get(0), Some("day"));
            assert_eq!(actions.get(1), Some("season"));
            assert_eq!(actions.get(2), Some("deposit 나 7"));
            assert_eq!(actions.get(3), None);
            for bad in [
                json!([[0, 0, 3]]),
                json!([[0, 0, 11]]),
                json!([[0, 1, 4]]),
                json!([[0, 0, u64::MAX]]),
            ] {
                assert!(
                    Actions::default()
                        .append(b"day\nseason\n", &bad, 0)
                        .is_err()
                )
            }
        }
    }
}

fn main() -> std::process::ExitCode {
    host::entry()
}
