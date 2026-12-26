import TapeStatus
import Lean.Elab.Command
import Lean.Util.CollectAxioms

namespace TapeProof
open Lean

def audit (names : List Name) : Elab.Command.CommandElabM Unit := do
  for n in names do
    unless (← getEnv).find? n |>.any (·.isTheorem) do throwError "{n}"
    for ax in ← Lean.collectAxioms n do
      unless [``propext,``Classical.choice,``Quot.sound].contains ax do throwError "{n} {ax}"

run_cmd audit [
  ``event_iff,``body_size,``decode_iff,``parse_iff,
  ``enough,``total,``short,``bad_mask,
  ``truncated,``bad_count,``complete,``narrowing,
  ``success_fit,``failure_fit,``step_fit,``trace_fit,
  ``capacity,``appended_fit,``history_bound,``inspect_fit,
  ``compact_aligned,``inspect_equal,``selection,``packed_size,
  ``unpack_pack,``exact_columns,``appended,``inspected,
  ``replay_reads,``parsed_result,``bounded_stride,``cutoff,
  ``select_none,``status_byte,``status_run,``read_status]

end TapeProof
