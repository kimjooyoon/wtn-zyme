import Selection

namespace Repack

structure Boundary where
  frame : Nat
  args : Nat
  last : Nat
  narrow : Nat
  source : Nat
  output : Nat
  events : Nat
  base : Nat
  compact : Nat
  summary : Bool
  choice : Option Bool
  selected : Nat
  deriving DecidableEq

def measure (overhead n g : Nat) : Boundary :=
  let choice := select overhead g (baseSize n g)
  let len := match choice with
    | some true => g + 143
    | some false => baseSize n g
    | none => 0
  ⟨g+5,argsSize n g,lastBytes n g,trim n g % 4,69+10*n,outputSize n g,4+n,
    baseSize n g,g+143,decide (g+5 ≤ cap),choice,len⟩

theorem strict (n g : Nat) :
    let w := measure 5 n g
    0 < w.selected ∧ w.selected ≤ w.base ∧
    (w.choice = some true ↔ w.summary = true ∧ w.compact < w.base) ∧
    (w.choice = some false ↔ w.summary = false ∨ w.base ≤ w.compact) := by
  simp only [measure,total]
  by_cases h : g + 5 ≤ cap ∧ g + 143 < baseSize n g
  · simp only [shorter,decide_eq_true h,decide_eq_true_eq,decide_eq_false_iff_not]
    grind
  · have pos : 0 < baseSize n g := by unfold baseSize; omega
    simp only [shorter,decide_eq_false h,decide_eq_true_eq,decide_eq_false_iff_not]
    grind

theorem silentLoss (n g : Nat) (band : 1048572 ≤ g ∧ g ≤ 1048576) :
    (measure 0 n g).choice = none ∧
    (measure 5 n g).choice = some false ∧
    (measure 5 n g).selected = baseSize n g ∧
    (measure 5 n g).summary = false := by
  have bad := (exactGap g (baseSize n g)).mpr band
  have over : ¬g + 5 ≤ cap := by unfold cap; omega
  simp [measure,bad,total,shorter,over]

end Repack

run_cmd Rewards.audit [``Repack.strict,``Repack.silentLoss]
