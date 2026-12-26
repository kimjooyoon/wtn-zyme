import Std
import Lean.Elab.Command
import Lean.Util.CollectAxioms

namespace Pattern

variable {α : Type} (width : α → Nat)

def offset (xs : List α) (i : Nat) : Nat := ((xs.take i).map width).sum

def span (xs : List α) : Nat := (xs.map width).sum

def copies (xs : List α) : Nat → List α
  | 0 => []
  | n + 1 => xs ++ copies xs n

theorem appendLeft (xs ys : List α) (i : Nat) (h : i < xs.length) :
    (xs ++ ys)[i]? = xs[i]? ∧ offset width (xs ++ ys) i = offset width xs i := by
  exact ⟨List.getElem?_append_left h, by unfold offset; rw [List.take_append_of_le_length (Nat.le_of_lt h)]⟩

theorem appendRight (xs ys : List α) (i : Nat) (h : xs.length ≤ i) :
    (xs ++ ys)[i]? = ys[i - xs.length]? ∧
    offset width (xs ++ ys) i = span width xs + offset width ys (i - xs.length) := by
  refine ⟨List.getElem?_append_right h, ?_⟩
  unfold offset span
  rw [List.take_append, List.take_of_length_le h, List.map_append, List.sum_append]

theorem sizes (xs : List α) (n : Nat) :
    (copies xs n).length = n * xs.length ∧ span width (copies xs n) = n * span width xs := by
  induction n with
  | zero => simp [copies, span]
  | succ k ih =>
    rw [copies, List.length_append, ih.1, Nat.succ_mul, Nat.succ_mul]
    have h : span width (xs ++ copies xs k) = span width xs + span width (copies xs k) := by
      simp [span]
    rw [h, ih.2]
    omega

theorem repeated (xs : List α) (nonempty : 0 < xs.length) (n i : Nat)
    (inside : i < (copies xs n).length) :
    (copies xs n)[i]? = xs[i % xs.length]? ∧
    offset width (copies xs n) i = i / xs.length * span width xs + offset width xs (i % xs.length) := by
  induction n generalizing i with
  | zero => simp [copies] at inside
  | succ k ih =>
    rw [copies, List.length_append] at inside
    rw [copies]
    by_cases h : i < xs.length
    · rw [Nat.mod_eq_of_lt h, Nat.div_eq_of_lt h, Nat.zero_mul, Nat.zero_add]
      exact appendLeft width xs _ i h
    · have le := Nat.le_of_not_lt h
      have hr := appendRight width xs (copies xs k) i le
      have hi := ih (i - xs.length) (by omega)
      have m := Nat.add_mod_right (i - xs.length) xs.length
      have d := Nat.add_div_right (i - xs.length) nonempty
      rw [Nat.sub_add_cancel le] at m d
      rw [hr.1, hr.2, hi.1, hi.2, m, d, Nat.succ_mul]
      exact ⟨rfl, by omega⟩

theorem sliced (xs : List α) (first count i : Nat) (h : i < count) :
    ((xs.drop first).take count)[i]? = xs[first + i]? ∧
    offset width ((xs.drop first).take count) i = offset width xs (first+i) - offset width xs first := by
  refine ⟨by rw [List.getElem?_take_of_lt h, List.getElem?_drop], ?_⟩
  unfold offset
  rw [List.take_take, Nat.min_eq_left (Nat.le_of_lt h), List.take_add, List.map_append, List.sum_append]
  omega

theorem sliceSize (xs : List α) (first count : Nat) (h : first + count ≤ xs.length) :
    ((xs.drop first).take count).length = count ∧
    span width ((xs.drop first).take count) = offset width xs (first+count) - offset width xs first := by
  refine ⟨by rw [List.length_take, List.length_drop]; omega, ?_⟩
  unfold span offset
  rw [List.take_add, List.map_append, List.sum_append]
  omega

theorem repeatBudget (n unit budget : Nat) (h : unit > 0) : n ≤ budget / unit ↔ n * unit ≤ budget :=
  Nat.le_div_iff_mul_le h

open Lean
run_cmd do
  for n in [``appendLeft, ``appendRight, ``sizes, ``repeated, ``sliced, ``sliceSize, ``repeatBudget] do
    unless (← getEnv).find? n |>.any (·.isTheorem) do throwError "{n}"
    for ax in ← Lean.collectAxioms n do
      unless [``propext,``Classical.choice,``Quot.sound].contains ax do throwError "{n} {ax}"

end Pattern
