use super::*;
pub(in crate::native::duel::phase::events) fn fixture(
    part: usize,
    ranges: Option<&[[i32; 4]]>,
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
    let unit = Unit::build(&src, &seed, &q, ranges)?;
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
