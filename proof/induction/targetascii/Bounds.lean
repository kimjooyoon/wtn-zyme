import Capture

namespace TargetAscii

def capacity := 1048576

theorem width_upper {v1 : Bool} {f : Fields} (ok : valid v1 f = true)
    (bounded : f.raw.length ≤ 65535) : 9 ≤ width f ∧ width f ≤ 131679 := by
  simp only [valid,admitted,Bool.and_eq_true,decide_eq_true_eq] at ok
  unfold width
  omega

theorem pair_fits {v1 : Bool} {f : Fields} (ok : valid v1 f = true)
    (bounded : f.raw.length ≤ 65535) :
    (render f).length ≤ 263358 ∧ (render f).length ≤ capacity := by
  have h := width_upper ok bounded
  rw [(split_offsets f).2.2,capacity]
  omega

def guard (w : Nat) (atRow : Nat) : Nat → Option Nat
  | 0 => none
  | n+1 => if atRow*w + w > capacity then some (3+atRow) else guard w (atRow+1) n

theorem first_overflow (w : Nat) (positive : 0 < w) (atRow n : Nat)
    (prior : atRow ≤ capacity / w) :
    guard w atRow n = if atRow + n ≤ capacity / w then none else some (3+capacity/w) := by
  induction n generalizing atRow with
  | zero => simp [guard,prior]
  | succ n ih =>
    have test : atRow+1 ≤ capacity / w ↔ atRow*w+w ≤ capacity := by
      rw [Nat.le_div_iff_mul_le positive,Nat.succ_mul]
    rw [guard]
    split
    · split
      · omega
      · congr 2
        omega
    · rename_i safe
      rw [ih _ (test.mpr (by omega)),show atRow + 1 + n = atRow + (n+1) by omega]

theorem all_fit (f : Fields) (n : Nat) :
    guard (width f) 0 n = none ↔ n * width f ≤ capacity := by
  have pos : 0 < width f := by
    unfold width
    omega
  rw [first_overflow _ pos _ _ (Nat.zero_le _),Nat.zero_add,← Nat.le_div_iff_mul_le pos]
  split <;> simp [*]

structure Boundary where
  name : Nat
  who : Nat
  raw : Nat
  rows : Nat
  fault : Option Nat
  size : Nat

def limitOK (s : Boundary) : Bool :=
  let w := 9 + s.name + s.who + 2*s.raw
  let error := if s.raw > 65535 then some 65535 else guard w 0 s.rows
  decide (0 < s.name ∧ s.name ≤ 500 ∧ 0 < s.who ∧ s.who ≤ 100 ∧ 0 < s.raw ∧
    0 < s.rows ∧ s.rows ≤ 4093 ∧ s.fault = error ∧
    s.size = (if s.fault.isNone then s.rows * w else 0) ∧ s.size ≤ capacity)

end TargetAscii
