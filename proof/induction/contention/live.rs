use super::*;
use std::fmt::Write;

fn render(t: &Trial) -> String {
    let window = |i: usize| {
        let [a, b] = t.slots[i];
        format!("⟨{a},{b}⟩")
    };
    let writer = |i: usize| {
        format!(
            "⟨{},{}⟩",
            window(i),
            attempt(&t.writes[usize::from(i != t.winner)])
        )
    };
    let reader = |i: usize| format!("⟨{},{}⟩", window(2 + i), fields(&t.reads[i]));
    format!(
        "⟨{},{},{},{},{},{}⟩",
        events(&t.prior),
        writer(0),
        writer(1),
        reader(0),
        reader(1),
        events(&t.disk)
    )
}

pub(super) fn write(suite: &Suite, src: &[u8], job: &Value, trials: &[Trial]) {
    let mut text = String::from(
        "import ContentionAudit\nnamespace Contention\nset_option maxRecDepth 8192\nset_option maxHeartbeats 6000000\n",
    );
    writeln!(
        text,
        "def program : Zyme.Packet := {}",
        packet(&suite.plan, src, job)
    )
    .unwrap();
    writeln!(text, "def actors : List Nat := {:?}", suite.ids).unwrap();
    for (i, t) in trials.iter().enumerate() {
        writeln!(text, "def round{i} : Race := {}", render(t)).unwrap();
    }
    let names = (0..trials.len())
        .map(|i| format!("round{i}"))
        .collect::<Vec<_>>();
    writeln!(text, "def races : List Race := [{}]", names.join(",")).unwrap();
    writeln!(text, "theorem observed : races.length = {} ∧ races.all (Race.checked program actors) = true := by decide +kernel",trials.len()).unwrap();
    text.push_str(
        "theorem packet_checked : Zyme.check program = some () := by decide +kernel
theorem actors_fit : ∀ i ∈ actors, i < Book.limit := by decide +kernel
theorem rejected : round0.mutations.map (Race.checked program actors) = List.replicate 6 false := by decide +kernel
theorem verified_trials : ∀ r ∈ races, Verified program actors r := by
  intro r present
  exact verify packet_checked actors_fit (List.all_eq_true.mp observed.2 r present)
run_cmd Lanes.audit [\x60\x60observed,\x60\x60packet_checked,\x60\x60actors_fit,\x60\x60rejected,\x60\x60verified_trials]
end Contention\n");
    fs::write(env::var_os("RACE_CASES").unwrap(), text).unwrap();
}
