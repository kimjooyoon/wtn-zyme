use super::fixture::*;
use serde_json::Value;
use std::{env, fmt::Write, fs};
use wtn_zyme::{Plan, book::Event};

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
