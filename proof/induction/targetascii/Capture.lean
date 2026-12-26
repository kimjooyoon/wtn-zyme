import Emit

namespace TargetAscii

structure Capture where
  fields : Fields
  previous : Option Nat
  legacyNow : Option Nat
  current : Option Nat
  historical : Bytes
  now : Bytes
  rendered : Bytes
  oldWidth : Nat
  newWidth : Nat

def project (v1 : Bool) (f : Fields) : Bytes :=
  match emit v1 f with
  | .ok xs => xs
  | .error _ => []

def checked (s : Capture) : Bool :=
  decide (s.previous = failAt true s.fields ∧ s.legacyNow = s.previous ∧
    s.current = failAt false s.fields ∧ s.historical = project true s.fields ∧
    s.now = s.historical ∧ s.rendered = project false s.fields ∧
    s.oldWidth = (if s.previous.isNone then width s.fields else 0) ∧
    s.newWidth = (if s.current.isNone then width s.fields else 0))

structure Verified (s : Capture) : Prop where
  stable : s.legacyNow = s.previous ∧ s.now = s.historical
  failure : s.current = failAt false s.fields
  preserved : s.current = none → s.previous = none ∧ s.rendered = s.historical
  legacy : s.previous = none → s.now = render s.fields ∧ s.oldWidth = width s.fields
  latest : s.current = none → s.rendered = render s.fields ∧ s.newWidth = width s.fields
  no_partial : s.current ≠ none → s.rendered = [] ∧ s.newWidth = 0
  narrow : s.current = none ↔
    s.previous = none ∧ s.fields.name.any high = false ∧ s.fields.who.any high = false

theorem verify {s : Capture} (ok : checked s = true) : Verified s := by
  obtain ⟨old,same,current,historical,now,new,a,b⟩ := of_decide_eq_true ok
  have narrow : s.current = none ↔
      s.previous = none ∧ s.fields.name.any high = false ∧ s.fields.who.any high = false := by
    rw [current,old,locate,locate]
    simp only [valid,Bool.and_eq_true,ascii_iff]
    grind
  have prior : s.previous = none → s.now = render s.fields ∧ s.oldWidth = width s.fields := by
    intro h
    simp [now,historical,project,emit,← old,h,a]
  have latest : s.current = none → s.rendered = render s.fields ∧ s.newWidth = width s.fields := by
    intro h
    simp [new,project,emit,← current,h,b]
  refine ⟨⟨same,now⟩,current,?_,prior,latest,?_,narrow⟩
  · intro h
    have good := (narrow.mp h).1
    exact ⟨good,(latest h).1.trans ((prior good).1.symm.trans now)⟩
  · intro h
    rw [new,project,emit,← current,b]
    cases e : s.current with
    | none => exact (h e).elim
    | some _ => exact ⟨rfl,rfl⟩

theorem all_verified {rows : List Capture} (ok : rows.all checked = true) :
    ∀ s ∈ rows, Verified s :=
  fun _ h => verify (List.all_eq_true.mp ok _ h)

end TargetAscii
