import Std

namespace Budget

def cap (left reserve request : Nat) := min (min request 4096) (left - reserve)
def auto (left reserve : Nat) := min 384 (max 112 ((left - reserve) / 4))
def debit (left reserve request charge : Nat) :=
  if charge ≤ cap left reserve request then charge else 0

theorem limited (left reserve request charge : Nat) :
    debit left reserve request charge ≤ request ∧
    debit left reserve request charge ≤ 4096 ∧
    debit left reserve request charge ≤ left - reserve := by
  unfold debit cap
  split <;> omega

theorem reserve_preserved (left reserve request charge : Nat) (h : reserve ≤ left) :
    reserve ≤ left - debit left reserve request charge := by
  have := (limited left reserve request charge).2.2
  omega

theorem conservative (left reserve request charge encoded : Nat)
    (h : encoded ≤ charge) (ok : charge ≤ cap left reserve request) :
    encoded ≤ request ∧ encoded ≤ left - reserve ∧ encoded ≤ 4096 := by
  unfold cap at ok
  omega

theorem no_admission (left reserve request : Nat) (h : left < reserve + 112) :
    cap left reserve request < 112 := by
  unfold cap
  omega

theorem automatic (left reserve : Nat) :
    cap left reserve (auto left reserve) ≤ 384 := by
  unfold cap auto
  omega

def used (reserve left : Nat) : List (Nat × Nat) → Nat
  | [] => 0
  | (request,charge) :: xs =>
    let d := debit left reserve request charge
    d + used reserve (left - d) xs

theorem cumulative (reserve left : Nat) (xs : List (Nat × Nat)) :
    used reserve left xs ≤ left - reserve := by
  induction xs generalizing left with
  | nil => simp [used]
  | cons head xs ih =>
    rcases head with ⟨request,charge⟩
    simp only [used]
    have h := (limited left reserve request charge).2.2
    have := ih (left - debit left reserve request charge)
    omega

theorem resume {α : Type} (xs : List α) (offset count : Nat) :
    (xs.drop offset).take count ++ xs.drop (offset + count) = xs.drop offset := by
  rw [← List.drop_drop, List.take_append_drop]

end Budget
