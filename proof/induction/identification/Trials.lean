import IdentifyAudit

namespace Identification

open Refine (Answer Tests Advance)

def coefficients (c : Candidate) :=
  (AffineDAG.classify .kernel (Lanes.plan c.packet)).map AffineDAG.pair

def inferred (c : Candidate) :=
  if 2 ≤ c.count then (solve c.history).map AffineDAG.pair else none

theorem recovered (c : Candidate) (pos : c.positive = true) (rich : Diverse c.history) :
    coefficients c = inferred c := by
  obtain ⟨f,r⟩ := represent pos
  obtain ⟨fit,_,iff⟩ := recognized r rich
  unfold coefficients inferred
  split
  · rename_i wide
    rw [iff.mpr wide,fit]
    rfl
  · rename_i short
    cases ok : AffineDAG.classify .kernel (Lanes.plan c.packet) with
    | none => rfl
    | some =>
      have wide : 2 ≤ c.count := (AffineDAG.classified.mp ok).2.1.resolve_left (by decide)
      contradiction

theorem observed {c : Candidate} {got : Option (UInt64 × UInt64)}
    (pos : c.positive = true) (rich : Diverse c.history)
    (same : inferred c = got) : coefficients c = got :=
  (recovered c pos rich).trans same

def outputs (k : Refine.Kernel) (xs : List UInt64) :=
  xs.map fun x => Refine.answer (k (Refine.inputs [x]))

def readings (c : Candidate) (xs : List UInt64) := xs.map fun x => c.stage.model.eval [x]

theorem observations {c : Candidate} {xs : List UInt64} {got : List (Option Answer)}
    (same : readings c xs = got) :
    outputs (Zyme.invoke c.packet) xs = got ∧ outputs (Refine.job c.packet) xs = got := by
  have v := Refine.verified c.validated
  rw [v.code,v.source]
  exact ⟨same,same⟩

theorem separation {c d : Candidate} {x : UInt64}
    (different : c.stage.model.eval [x] ≠ d.stage.model.eval [x]) :
    ¬Equivalent c d ∧ Zyme.invoke c.packet (Refine.inputs [x]) ≠
      Zyme.invoke d.packet (Refine.inputs [x]) := by
  constructor
  · intro eq
    rw [eq.models] at different
    contradiction
  · intro same
    rw [(Refine.verified c.validated).code,(Refine.verified d.validated).code] at same
    exact different (congrArg Refine.answer same)

theorem hidden_location {c d : Candidate} {x : UInt64} {i j : Nat}
    (eq : Equivalent c d) (l : AffineDAG.slow c.packet x = .error i)
    (r : AffineDAG.slow d.packet x = .error j) (diff : i ≠ j) :
    AffineDAG.slow c.packet x ≠ AffineDAG.slow d.packet x ∧
    Zyme.invoke c.packet (AffineDAG.probe x) = none ∧
    Zyme.invoke d.packet (AffineDAG.probe x) = none := by
  have same := AffineDAG.reference c.packet x
  rw [l,← (Lanes.implemented (checked c) (Lanes.valid (checked c)).parsed).2] at same
  rw [← eq.compiled,l,r]
  exact ⟨fun h => diff (Except.error.inj h),same.symm,same.symm⟩

theorem forced_exit {c d : Candidate} {tail : List Tests} {xs : Tests} {s : Refine.Stage}
    (pos : c.positive = true) (rich : Diverse c.history)
    (fix : Advance c.stage xs s) (later : Refine.Steps s tail d.stage) :
    d.positive = false ∧ solve d.history = none ∧
      ∃ e ∈ xs, ¬Refine.Fits c.stage.model e ∧ Refine.Fits d.stage.model e := by
  have no := permanent pos rich fix later
  exact ⟨ineligible no.1,no.2,Refine.permanent fix later⟩

theorem duplicates_only {c : Candidate} (pos : c.positive = true) (size : 2 ≤ c.count)
    (slow : coefficients c = none) : ∀ a ∈ c.history, a.args = [0] := by
  obtain ⟨_,r⟩ := represent pos
  have none := Option.map_eq_none_iff.mp slow
  exact zero_only (AffineDAG.live (checked c)) size r.graph.extraction none (recorded r)

run_cmd Lanes.audit [
  ``recovered,``observed,``observations,``separation,``hidden_location,``forced_exit,``duplicates_only]

end Identification
