use super::*;
use std::fmt::Write;

fn sample(r: &Step) -> String {
    let item = match r.kind {
        Skip => "none",
        Data => "some .data",
        Lookup => "some .lookup",
        Plain => "some .plain",
        Learned => "some .learned",
        Feedback => "some .feedback",
        Image => "some .image",
    };
    let guard = r
        .guard
        .map_or_else(|| "none".to_string(), |[a, b]| format!("some ({a},{b})"));
    format!(
        "⟨{item},{},{:?},{:?},{guard}⟩",
        r.serial, r.live, r.programs
    )
}

pub fn verify(steps: &[Step]) -> Value {
    let mut src="import HandleAudit\nnamespace Handles\nset_option maxRecDepth 4096\nset_option maxHeartbeats 3000000\n".to_string();
    let mut blocks = vec![];
    for (i, block) in steps.chunks(10).enumerate() {
        let name = format!("part{i}");
        let rows = block.iter().map(sample).collect::<Vec<_>>();
        writeln!(
            src,
            "def {name} : List Sample := [\n  {}]",
            rows.join(",\n  ")
        )
        .unwrap();
        blocks.push(name)
    }
    writeln!(
        src,
        "def observations : List Sample := List.flatten [{}]",
        blocks.join(",")
    )
    .unwrap();
    src.push_str(
        "theorem observed : verify {} observations = true := by decide +kernel
theorem indexed {xs ys : List Sample} {r : Sample} (partition : observations = xs ++ r :: ys) :
    let s := actual (xs ++ [r])
    Valid s ∧ Unique s ∧ Measured s r ∧
    ∀ key, (key ∈ r.live ↔ ∃ k, record s key = some (key,k)) ∧
      (key ∈ r.programs ↔ ∃ k, record s key = some (key,k) ∧ program k = true) := by
  apply sample_correct
  rw [← partition]
  exact observed
run_cmd Refine.inspectProofs [\x60\x60observed,\x60\x60indexed]
end Handles\n",
    );
    fs::write(env::var_os("HANDLE_CASES").unwrap(), src).unwrap();
    json!({"live":2,"steps":steps.len(),"resident":steps.iter().map(|s|s.live.len()).sum::<usize>(),
           "programs":steps.iter().map(|s|s.programs.len()).sum::<usize>(),"guards":steps.iter().filter(|s|s.guard.is_some()).count()})
}
