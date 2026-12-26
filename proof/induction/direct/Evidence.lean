import Credits
import Audit
import Lean.Elab.Command
import Lean.Util.CollectAxioms

namespace Adaptive.Direct

open Book

def fast (engine : Engine D) (d : D) (mask : Nat) (xs : List Event) : Answer :=
  observe (drive engine (bypass mask) d ⟨[],[],0⟩ xs)

variable {q : Zyme.Packet} {mask : Nat} {xs : List Event} {r : Answer}

theorem baseline (valid : Zyme.check q = some ()) (hot : detects q 4 [] mask = true)
    (safe : admissible xs = true) (engine : Engine D) (d : D) :
    outcome engine d (Zyme.meaning q) mask [] (xs.map wire) = fast engine d mask xs := by
  have fit : xs.all Event.fits = true := (Bool.and_eq_true_iff.mp safe).2
  exact congrArg observe ((direct valid hot).2.2.2 _ engine d [] 0 xs fit).2.2

theorem receipt (valid : Zyme.check q = some ()) (hot : detects q 4 [] mask = true)
    (safe : admissible xs = true) (sample : fast step {} mask xs = r) :
    Snapshot q mask [] (xs.map wire) r step compact ∧ fast compact {} mask xs = r := by
  exact ⟨receipt_case _ _ _ _ _ valid ((baseline valid hot safe _ _).trans sample),
    (compact_observed _ _ _ _).symm.trans sample⟩

theorem mixed (valid : Zyme.check q = some ()) (hot : detects q 4 [] mask = true)
    (safe : admissible xs = true) (sample : fast (cacheEngine false) {} mask xs = r) :
    CachedSnapshot q mask [] (xs.map wire) r ∧
    ∀ shrink, fast (cacheEngine shrink) {} mask xs = r := by
  have eq : fast audited {} mask xs = r :=
    (cache_observed false _ empty_cache _ _).trans sample
  exact ⟨mixed_case _ _ _ _ _ valid ((baseline valid hot safe _ _).trans sample),
    fun shrink => (cache_observed shrink _ empty_cache _ _).symm.trans eq⟩

theorem credit (valid : Zyme.check q = some ()) (hot : detects q 4 [] mask = true)
    (hm : mask = 4 ∨ mask = 8 ∨ mask = 12) (safe : admissible xs = true)
    (sample : credits mask 0 0 [] xs = r) :
    Snapshot q mask [] (xs.map wire) r audited audited ∧ fast Adaptive.projected 0 mask xs = r := by
  rw [← sample]
  exact ⟨fused valid hot hm safe,fuse _ _ _ _ _⟩

theorem necessary (valid : Zyme.check q = some ()) (safe : admissible xs = true)
    (sample : outcome step {} (Zyme.meaning q) mask [] (xs.map wire) = r)
    (different : fast step {} mask xs ≠ r) :
    detects q 4 [] mask = false ∧ Snapshot q mask [] (xs.map wire) r step compact ∧
    fast step {} mask xs ≠ r := by
  refine ⟨?_,receipt_case _ _ _ _ _ valid sample,different⟩
  cases hot : detects q 4 [] mask with
  | false => rfl
  | true => exact False.elim (different ((baseline valid hot safe _ _).symm.trans sample))

open Lean

def inspectProofs (names : List Name) : Elab.Command.CommandElabM Unit := do
  for n in names do
    for ax in ← Lean.collectAxioms n do
      unless [``propext, ``Classical.choice, ``Quot.sound].contains ax do throwError "{n} {ax}"

run_cmd inspectProofs [``mapped,``test_node,``coverage,``executable,``total_test,``evaluation,
  ``roots_forward,``meaning_eq,``route,``Direct.run,``direct,``credit_cell,``fuse,``fused,
  ``baseline,``receipt,``mixed,``Direct.credit,``necessary]

end Adaptive.Direct
