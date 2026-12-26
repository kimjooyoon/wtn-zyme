import Witness
import Compiler
import Lean.Elab.Command
import Lean.Util.CollectAxioms

open Lean Adaptive

run_cmd do
  for n in [``Adaptive.append, ``counts, ``Adaptive.skip, ``rollback, ``Adaptive.advance,
      ``recorded, ``discarded, ``project, ``replay, ``clean, ``write_ops, ``bounded,
      ``certified, ``no_writes, ``eligibility, ``publish, ``Witness.trace, ``Witness.accept,
      ``Witness.reject, ``Witness.reads_change_control, ``Witness.failure_changes_feedback,
      ``simulation, ``compact_sim, ``retirement, ``compact_replay, ``credit_sim,
      ``Adaptive.projection, ``audit_failure, ``mask_required, ``complete, ``drive_replay,
      ``Adaptive.observed, ``compact_observed, ``projection_observed, ``job_meaning,
      ``compiled, ``authorized, ``credit_mask, ``compiler_replay, ``receipt_case, ``audit_case] do
    for ax in ← Lean.collectAxioms n do
      unless [``propext, ``Classical.choice, ``Quot.sound].contains ax do throwError "{n} {ax}"

def main : IO Unit := do
  let t := Witness.outcome
  IO.println (Json.mkObj [("ok", toJson true), ("consumed", toJson t.control.index),
    ("emitted", toJson t.log.length), ("writes", toJson (writes t.log).length),
    ("failed", toJson ((receipts t.log).count Book.failed))]).compress
