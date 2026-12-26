use super::*;
use std::{fmt::Write, fs};

fn render(w: &Walk) -> String {
    let mut replies = Vec::with_capacity(w.pages.len());
    for (from, (free, earned, next, rows)) in &w.pages {
        let token = next
            .map(|id| format!("some {id}"))
            .unwrap_or_else(|| "none".into());
        let items = rows
            .iter()
            .map(|(id, x, y)| format!("({id},⟨{x},{y}⟩)"))
            .collect::<Vec<_>>();
        replies.push(format!(
            "⟨{},⟨{free},{earned}⟩,([{}],{token})⟩",
            from.unwrap_or(0),
            items.join(",")
        ));
    }
    format!(
        "⟨{},{},[{}]⟩",
        w.actor,
        w.start.unwrap_or(0),
        replies.join(",")
    )
}

pub(super) fn write(case: &Case, plan: &wtn_zyme::Plan, src: &[u8], walks: &[Walk]) {
    let mut text = String::from(
        "import HoldingsAudit\nnamespace Holdings\nset_option maxRecDepth 16384\nset_option maxHeartbeats 8000000\n",
    );
    writeln!(
        text,
        "def program : Zyme.Packet := {}",
        fixture::packet(plan, src, &case.job)
    )
    .unwrap();
    writeln!(text, "def inputs : Lanes.Rows := {:?}", case.inputs).unwrap();
    writeln!(
        text,
        "def history : List Book.Event := {}",
        fixture::events(&case.events)
    )
    .unwrap();
    let mut ids = case
        .events
        .iter()
        .filter(|e| e[0] == 5)
        .map(|e| e[2])
        .collect::<Vec<_>>();
    ids.sort_by_cached_key(|i| format!("c{i}"));
    writeln!(text, "def ids : List Nat := {ids:?}").unwrap();
    let retired = case
        .events
        .iter()
        .find(|e| e[0] == 6 && e[1] == u64::from(walks[0].actor))
        .unwrap()[2];
    writeln!(text, "def cancelled : Nat := {retired}").unwrap();
    for (i, w) in walks.iter().enumerate() {
        writeln!(text, "def w{i} : Walk := {}", render(w)).unwrap();
    }
    let names = (0..walks.len())
        .map(|i| format!("w{i}"))
        .collect::<Vec<_>>();
    writeln!(text, "def walks : List Walk := [{}]", names.join(",")).unwrap();
    writeln!(
        text,
        "theorem capacity : walks.length = {} ∧ bounded walks := by decide +kernel",
        walks.len()
    )
    .unwrap();
    text.push_str(
        "theorem source_checked : Zyme.check program = some () := by decide +kernel
theorem emitted : executed program inputs history := by decide +kernel
theorem ordered : reflects (Book.run {} history).1 ids = true := by decide +kernel
theorem observed :
    walks.all (fun w => w.checked (Book.run {} history).1) = true ∧
    (Book.run {} history).1.claim cancelled = .cancelled w0.actor ∧
    (mutations w0 cancelled).map (fun w => w.checked (Book.run {} history).1) =
      List.replicate 9 false := by
  simp only [Walk.checked,catalog,sorted_keys ordered]
  decide +kernel
theorem live : EventFrame.Generated program inputs history ∧ Book.failed ∉ (Book.run {} history).2 ∧
    bounded walks ∧ ∀ w ∈ walks, Exact (Book.run {} history).1 w ∧
      Exact (Book.Streaming.replay {} history) w :=
  compiled source_checked emitted capacity.2 observed.1
run_cmd Lanes.audit [\x60\x60capacity,\x60\x60source_checked,\x60\x60emitted,\x60\x60ordered,\x60\x60observed,\x60\x60live]
end Holdings\n");
    fs::write(env::var_os("HOLDINGS_CASES").unwrap(), text).unwrap();
}
