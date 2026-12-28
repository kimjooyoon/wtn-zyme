use super::*;
pub(in crate::native::duel::phase::events) fn fixture(
    part: usize,
    ranges: Option<&[[i32; 4]]>,
    program: bool,
) -> Result<(Vec<u8>, Unit, Task)> {
    let bounds: Value = serde_json::from_slice(lifecycle::HISTORY)?;
    let schema: Value = serde_json::from_slice(lifecycle::SCHEMA)?;
    let ids = array(&bounds["ids"])?;
    let steps = array(&bounds["history"])?;
    let (index, spans) = match part {
        0 => (0, json!([[0, 1, 4096, 1]])),
        1 => (10, json!([[1023, -1, 1024, 32]])),
        _ => return Err("events_trial".into()),
    };
    let mut seed = vec![];
    let mut agent = Agent::open(None).map_err(|_| "events_seed")?;
    for step in &steps[..index] {
        if step[1] == 0 {
            let src = lifecycle::source(&array(step)?[3..], ids, &schema)?;
            seed.extend(lifecycle::prepare(&mut agent, &src)?.1);
        }
    }
    let step = &steps[index];
    let src = lifecycle::source(&array(step)?[3..], ids, &schema)?;
    let q = super::super::super::pack::selector(part)?;
    let inferred = agent
        .request(&json!([64, 123, q[1], 512]))
        .map_err(|_| "events_pack")?;
    check(inferred[4] == spans, "events_pack_frame")?;
    let unit = Unit::select(&src, &seed, &q, ranges, program)?;
    let mut batch = seed.clone();
    batch.extend(&unit.statements);
    let labels = array(&step[2])?
        .iter()
        .map(|idx| {
            let i = idx.as_u64().ok_or("events_idx")? as usize;
            bounds["states"][i].as_str().ok_or("events_state")
        })
        .collect::<std::result::Result<Vec<_>, _>>()?;
    let day = step[0].as_u64().ok_or("events_day")?;
    let answers = if let Some(spec) = ranges {
        windows::answer(spec, day, &labels)?
    } else {
        let opened = Batch::open(
            &unit.frame,
            &digest(&unit.words[0])?,
            &digest(&unit.words[1])?,
            &digest(&unit.words[2])?,
        )
        .map_err(|_| "events_trial_frame")?;
        opened
            .reads
            .render(day, |id| labels.get(id as usize).copied())
            .map_err(|_| "events_view")?
    };
    let reads = unit.queries.clone();
    let ack = format!("{{\"added\":{}}}\n", unit.writes).into_bytes();
    Ok((
        seed,
        unit,
        Task {
            batch,
            reads,
            answers,
            ack,
        },
    ))
}

impl Unit {
    pub fn build(
        src: &Value,
        ledger: &[u8],
        spans: &Value,
        ranges: Option<&[[i32; 4]]>,
    ) -> Result<Self> {
        Self::select(src, ledger, spans, ranges, false)
    }
    pub(in crate::native::duel::phase::events) fn select(
        src: &Value,
        ledger: &[u8],
        spans: &Value,
        ranges: Option<&[[i32; 4]]>,
        program: bool,
    ) -> Result<Self> {
        let op = if program { 131 } else { 128 };
        let mut agent = Agent::open(None).map_err(|_| "events_init")?;
        let (key, statements) = lifecycle::prepare(&mut agent, src)?;
        let pin = hash(ledger);
        let approved = hash(&statements);
        let q = if let Some(spec) = ranges {
            json!([64, op, pin, key, src, [], spec, 0])
        } else {
            json!([64, 114, pin, key, src, [], 7, spans, 0])
        };
        let start = Instant::now();
        let ready = agent.prepare_commit(&q).map_err(|_| "events_compile")?;
        let header = ready.header();
        let seal = header[1][3].as_str().ok_or("events_tag")?.to_owned();
        let frame = ready
            .release(&digest(&seal)?, MAX_FRAME)
            .map_err(|_| "events_release")?;
        let msr = start.elapsed().as_nanos().try_into()?;
        let ticket = agent
            .request(&json!([64, 117, ledger.len(), approved, q]))
            .map_err(|_| "cuts_compile")?;
        let read = windows::verify_resume(&mut agent, ledger.len(), &approved, &q, &ticket)?;
        if let Some(spec) = ranges {
            use wtn_zyme::book::fused::windows::Commit;
            let open = if program {
                Commit::open_program
            } else {
                Commit::open_windows
            };
            let opened = open(&frame, &digest(&pin)?, &digest(&seal)?, &digest(&approved)?)
                .map_err(|_| "windows_open")?;
            let writes = opened.count;
            let verbs = opened.verbs;
            let shape = opened.reads.shape();
            let [lo, hi] = opened.reads.bounds();
            let bound = opened.reads.view_bound();
            let count = opened.reads.rows();
            let queries = windows::queries(spec)?;
            let [_, _, positions, visits, _] = super::super::sweep::batch::cost(spec);
            check(
                shape == [positions, visits]
                    && opened.statements.as_bytes() == statements
                    && count == spec.iter().map(|r| r[3] as usize).sum::<usize>()
                    && bound == 384 * count
                    && header
                        == json!([
                            64,
                            [op, 3, pin, seal],
                            [
                                writes,
                                verbs,
                                positions,
                                visits,
                                frame.len(),
                                [if program { 131 } else { frame[4] }, count, lo, hi, bound]
                            ],
                            null,
                            false
                        ]),
                "windows_binding",
            )?;
            let words = vec![
                pin,
                seal,
                approved,
                verbs.to_string(),
                writes.to_string(),
                statements.len().to_string(),
                (opened.required_reads() | 16).to_string(),
                lo.to_string(),
                hi.to_string(),
                positions.to_string(),
                bound.to_string(),
            ];
            return Ok(Self {
                read,
                ticket,
                frame,
                words,
                msr,
                statements,
                queries,
                writes,
                verbs,
                shape,
            });
        }
        let batch = Batch::open(&frame, &digest(&pin)?, &digest(&seal)?, &digest(&approved)?)
            .map_err(|_| "events_open")?;
        let shape = batch.reads.shape();
        let [low, high] = batch.reads.bounds();
        let writes = batch.count;
        let verbs = batch.verbs;
        check(
            batch.statements.as_bytes() == statements
                && header
                    == json!([
                        64,
                        [114, 3, pin, seal],
                        [writes, verbs, shape[0], shape[1], frame.len()],
                        null,
                        false
                    ]),
            "events_binding",
        )?;
        let mut ids = String::new();
        for (id, weight) in batch.reads.segments() {
            for _ in 0..weight {
                write!(ids, " c{id}")?;
            }
        }
        let queries = QUERIES
            .map(|name| format!("{name}{ids}\n"))
            .join("")
            .into_bytes();
        let words = vec![
            pin,
            seal,
            approved,
            verbs.to_string(),
            writes.to_string(),
            statements.len().to_string(),
            (batch.required_reads() | 16).to_string(),
            low.to_string(),
            high.to_string(),
        ];
        Ok(Self {
            read,
            ticket,
            frame,
            words,
            msr,
            statements,
            queries,
            writes,
            verbs,
            shape,
        })
    }
    pub fn command(&self, bin: &Path, dir: &Path) -> Command {
        let mut c = Command::new(bin);
        c.arg(self.frame[0].to_string()).arg(dir).args(&self.words);
        c
    }
}
