use super::{ORDER, Result, Task, Triple, Value, check, hash, json, subject};

pub(in super::super) const FILE: &str = "wtn-zyme/source/src/native/duel/gather/trace.rs";

fn digest(group: &str, task: &Task, series: &Value) -> Result<String> {
    Ok(hash(&serde_json::to_vec(&(
        "zyme.gather.1",
        group,
        subject(task),
        ORDER,
        series,
    ))?))
}

pub(super) fn seal(group: &str, task: &Task, samples: Vec<Triple>) -> Result<Value> {
    let series = json!(samples);
    let tag = digest(group, task, &series)?;
    Ok(json!([group, subject(task), series, tag]))
}

pub(super) fn verify(row: &Value, group: &str, task: &Task, bound: bool) -> Result<()> {
    check(
        row.as_array()
            .is_some_and(|v| v.len() == 3 + usize::from(bound))
            && row[0] == group
            && row[1] == subject(task),
        "gather_subject",
    )?;
    if bound {
        check(
            row[3] == digest(group, task, &row[2])?,
            "gather_trace_binding",
        )?;
    }
    Ok(())
}

#[test]
fn individual_sample_swaps_are_caught_before_summarizing() -> Result<()> {
    let [a, b] = super::tasks(0)?;
    let mut first = seal("canceled", &a, vec![[0, 0, 111, 222, 333, 444, 555, 666]])?;
    let mut second = seal("canceled", &b, vec![[0, 0, 112, 222, 333, 444, 555, 666]])?;
    verify(&first, "canceled", &a, true)?;
    assert!(verify(&first, "canceled", &a, false).is_err());
    std::mem::swap(&mut first[2], &mut second[2]);
    assert!(verify(&first, "canceled", &a, true).is_err());
    assert!(verify(&second, "canceled", &b, true).is_err());
    first[3] = second[3].clone();
    assert!(verify(&first, "canceled", &a, true).is_err());
    Ok(())
}
