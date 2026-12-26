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

include!("delivery/builder.rs");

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
