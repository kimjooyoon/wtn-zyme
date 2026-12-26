import Std

namespace Checks

structure Ticket where
  context : List Nat
  targets : List Nat
  priority : Nat
  id : Nat

def batch (head : Ticket) (pending : List Ticket) : List Ticket :=
  head :: pending.filter (fun t => t.context == head.context)

def unique (xs : List Nat) := xs.foldr (fun x acc => if x ∈ acc then acc else x :: acc) []

theorem unique_mem (x : Nat) (xs : List Nat) : x ∈ unique xs ↔ x ∈ xs := by
  induction xs with
  | nil => simp [unique]
  | cons a xs ih =>
    change x ∈ (if a ∈ unique xs then unique xs else a :: unique xs) ↔ x ∈ a :: xs
    split
    · rename_i h
      rw [List.mem_cons, ← ih]
      constructor
      · exact Or.inr
      · rintro (rfl | k) <;> assumption
    · simp only [List.mem_cons, ih]

theorem isolated (h t : Ticket) (ts : List Ticket) (m : t ∈ batch h ts) :
    t.context = h.context := by
  simp only [batch, List.mem_cons, List.mem_filter, beq_iff_eq] at m
  rcases m with rfl | ⟨_, same⟩ <;> simp_all

theorem covers (h t : Ticket) (ts : List Ticket) (m : t ∈ ts)
    (c : t.context = h.context) (x : Nat) (p : x ∈ t.targets) :
    x ∈ unique ((batch h ts).flatMap Ticket.targets) := by
  rw [unique_mem]
  apply List.mem_flatMap.mpr
  exact ⟨t, by simp [batch,m,c], p⟩

theorem ordered (a b : List Nat) (x y : Nat) (diff : x ≠ y) :
    a ++ x :: y :: b ≠ a ++ y :: x :: b := by
  simp [diff]

def delta (a b : Nat) := (b-a)+(a-b)
def sign (a b tol : Nat) :=
  if delta a b * 10000 ≤ tol*a then 0 else if a < b then 1 else 2

structure Forecast where
  id : List Nat
  direction : Nat
  tolerance : Nat
  bound : Nat

def matchesRow (p : Forecast) (k : List Nat) (a b : Nat) : Prop :=
  k = p.id ∧ sign a b p.tolerance = p.direction ∧ delta a b ≤ p.bound

theorem stable (p : Forecast) (k : List Nat) (a b : Nat)
    (ok : matchesRow p k a b) (flat : p.direction = 0) :
    delta a b * 10000 ≤ p.tolerance*a := by
  have h := ok.2.1.trans flat
  unfold sign at h
  split at h
  · assumption
  · split at h <;> contradiction

theorem scopedEdge (p : Forecast) (k : List Nat) (a b : Nat)
    (ok : matchesRow p k a b) (k' : List Nat) (ne : k' ≠ k) :
    ¬ matchesRow p k' a b := by
  exact fun h => ne (h.1.trans ok.1.symm)

theorem unexpected (p : Forecast) (k : List Nat) (a b : Nat)
    (bad : sign a b p.tolerance ≠ p.direction ∨ p.bound < delta a b) :
    ¬ matchesRow p k a b := by
  intro h
  rcases bad with m | m
  · exact m h.2.1
  · exact Nat.not_lt_of_le h.2.2 m

theorem noOffset {α : Type} (ps : List α) (ok : α → Prop) (p : α)
    (m : p ∈ ps) (bad : ¬ ok p) : ¬ (∀ q ∈ ps, ok q) :=
  fun f => bad (f p m)

end Checks
