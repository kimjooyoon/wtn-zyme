import TapeWire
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
  ``truncated,``bad_count,``complete,``narrowing]

end TapeProof
