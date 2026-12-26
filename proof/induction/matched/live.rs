use super::*;
use std::fmt::Write;

type Label = (u64, u64, u64, u64, u64, Vec<u64>);

fn packet(plan: &Plan, src: &[u8], job: &Value) -> String {
    let artifact = plan.artifact();
    let instructions: Vec<Vec<u64>> = from_value(job[3].clone()).unwrap();
    let code: Vec<Vec<u64>> = from_value(artifact[2].clone()).unwrap();
    let roots: Vec<Vec<u64>> = from_value(artifact[3].clone()).unwrap();
    let nodes: Vec<Label> = from_value(artifact[5][2].clone()).unwrap();
    let sinks: Vec<u64> = from_value(artifact[5][3].clone()).unwrap();
    assert_eq!(
        artifact,
        json!([4, [], code, roots, [], [1, 0, nodes, sinks]])
    );
    assert_eq!(job, &json!([1, 0, [], instructions]));
    format!(
        "⟨{instructions:?},{src:?},{},{code:?},{roots:?},{nodes:?},{sinks:?}⟩",
        plan.arity()
    )
}

fn events(rows: &[Event]) -> String {
    let cells = rows
        .iter()
        .map(|[op, a, b, n]| format!("⟨{op},{a},{b},{n}⟩"))
        .collect::<Vec<_>>();
    format!("[{}]", cells.join(","))
}

fn fields(view: &View) -> String {
    let values = view
        .fields
        .iter()
        .map(|(total, earned)| {
            let cash = earned.map_or_else(|| "none".to_string(), |n| format!("some {n}"));
            format!("({total},{cash})")
        })
        .collect::<Vec<_>>();
    let [ff, fe, w] = view.totals;
    format!("⟨[{}],{ff},{fe},{w}⟩", values.join(","))
}

fn attempt(t: &Capture) -> String {
    let [mask, lo, hi, c, d, e, f, remaining, step, writes] = t.access;
    let scope = format!("⟨{mask},({lo},{hi}),({c},{d}),({e},{f}),{step}⟩");
    let status = t.fault.map_or_else(
        || "none".to_string(),
        |(code, i)| format!("some ({code},{i})"),
    );
    format!(
        "⟨{scope},{remaining},{writes},{},{},{:?},{},{status},{},{},{}⟩",
        t.before,
        t.version,
        t.inputs,
        events(&t.events),
        t.after,
        fields(&t.old),
        fields(&t.new)
    )
}

pub fn write(plan: &Plan, src: &[u8], job: &Value, ids: &[u16], rows: &[Capture], log: &[Event]) {
    let mut source = String::from(
        "import MatchedAudit\nnamespace MatchedBridge\nset_option maxRecDepth 8192\nset_option maxHeartbeats 6000000\n",
    );
    writeln!(
        source,
        "def program : Zyme.Packet := {}",
        packet(plan, src, job)
    )
    .unwrap();
    writeln!(source, "def actors : List Nat := {ids:?}").unwrap();
    writeln!(source, "def journal : List Book.Event := {}", events(log)).unwrap();
    for (i, t) in rows.iter().enumerate() {
        writeln!(source, "def row{i} : Attempt := {}", attempt(t)).unwrap();
    }
    let names = (0..rows.len())
        .map(|i| format!("row{i}"))
        .collect::<Vec<_>>();
    writeln!(
        source,
        "def evidence : List Attempt := [{}]",
        names.join(",")
    )
    .unwrap();
    source.push_str(
        "theorem packet_checked : Zyme.check program = some () := by decide +kernel
theorem observed : check program actors [] evidence = true := by decide +kernel
theorem published : replay [] evidence = journal := by decide +kernel
theorem exact : commits [] evidence = journal :=
  (replay_exact packet_checked observed).symm.trans published
theorem indexed {xs ys : List Attempt} {t : Attempt} (cut : evidence = xs ++ t::ys) :
    Corresponds program actors (commits [] xs) t := by
  apply checked_index packet_checked (ys := ys)
  rw [← cut]
  exact observed
run_cmd Lanes.audit [\x60\x60packet_checked,\x60\x60observed,\x60\x60published,\x60\x60exact,\x60\x60indexed]
end MatchedBridge\n");
    fs::write(env::var_os("MATCH_CASES").unwrap(), source).unwrap();
}
