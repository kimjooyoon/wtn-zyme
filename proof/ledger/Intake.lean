import Std

namespace Intake

variable {α : Type} [DecidableEq α]

def pick : List α → Option α
  | [] => none
  | x :: xs => if ∀ y ∈ xs, y = x then some x else none

theorem exact_bytes (xs : List α) (x : α) :
    pick xs = some x ↔ x ∈ xs ∧ ∀ y ∈ xs, y = x := by
  cases xs with
  | nil => simp [pick]
  | cons a rest =>
    constructor
    · intro h
      simp only [pick] at h
      split at h
      · rename_i uniform
        cases h
        exact ⟨List.mem_cons_self, fun y hy => (List.mem_cons.mp hy).elim id (uniform y)⟩
      · contradiction
    · rintro ⟨_, uniform⟩
      have eq := uniform a List.mem_cons_self
      subst x
      exact ite_eq_left fun y hy => uniform y (List.mem_cons_of_mem _ hy)

theorem reorder {xs ys : List α} (p : xs.Perm ys) : pick xs = pick ys := by
  have same : ∀ x, pick xs = some x ↔ pick ys = some x := by
    intro x
    simp only [exact_bytes, p.mem_iff]
  cases hx : pick xs with
  | some x => exact ((same x).mp hx).symm
  | none =>
    cases hy : pick ys with
    | none => rfl
    | some y => rw [← hx, (same y).mpr hy]

theorem conflict {xs : List α} {x y : α} (a : x ∈ xs) (b : y ∈ xs) (ne : x ≠ y) :
    pick xs = none := by
  cases h : pick xs with
  | none => rfl
  | some z =>
    have all := ((exact_bytes xs z).mp h).2
    exact (ne ((all x a).trans (all y b).symm)).elim

def publish (stored : Option α) (xs : List α) := stored.or (pick xs)

theorem no_overwrite (old : α) (xs : List α) : publish (some old) xs = some old := rfl

theorem replay (old : Option α) (xs : List α) :
    publish (publish old xs) xs = publish old xs := by
  cases old <;> simp [publish] <;> cases pick xs <;> rfl

inductive Next where
  | hold | stop | review

def recover (bound : Bool) (input : α) (stored : Option α) : Next :=
  match bound, stored with
  | true, some bytes => if bytes = input then .stop else .review
  | _, _ => .hold

theorem stop_iff (bound : Bool) (input : α) (stored : Option α) :
    recover bound input stored = .stop ↔ bound = true ∧ stored = some input := by
  cases bound <;> cases stored <;> simp [recover]

theorem unknown (bound : Bool) (input : α) (stored : Option α) :
    recover bound input stored = .hold ↔ bound = false ∨ stored = none := by
  cases bound <;> cases stored <;> simp [recover]
  split <;> simp

end Intake
