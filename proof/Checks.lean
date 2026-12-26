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

structure Cost where
  original : Nat
  candidate : Nat
  tolerance : Nat

def admitted (cs : List Cost) (primary : Cost) : Prop :=
  (∀ c ∈ cs, c.candidate ≤ c.original) ∧
    primary.original * primary.tolerance + 1 ≤
      (primary.original - primary.candidate) * 10000

theorem chosen (cs : List Cost) (p : Cost) (h : admitted cs p) :
    p.candidate < p.original ∧ sign p.original p.candidate p.tolerance = 2 := by
  have smaller : p.candidate < p.original := by
    have := h.2
    omega
  refine ⟨smaller, ?_⟩
  unfold sign delta
  have ordered := Nat.le_of_lt smaller
  rw [Nat.sub_eq_zero_of_le ordered, Nat.zero_add, Nat.mul_comm p.tolerance p.original]
  have outside : p.original * p.tolerance < (p.original - p.candidate) * 10000 := h.2
  simp [Nat.not_le.mpr outside, Nat.not_lt_of_le ordered]

theorem veto (cs : List Cost) (p c : Cost) (mem : c ∈ cs)
    (up : c.original < c.candidate) : ¬ admitted cs p :=
  fun h => Nat.not_le.mpr up (h.1 c mem)

theorem boundary (cs : List Cost) (p : Cost)
    (h : (p.original - p.candidate) * 10000 ≤ p.original * p.tolerance) :
    ¬ admitted cs p :=
  fun yes => Nat.not_lt_of_le h yes.2

theorem target (a b goal : Nat) (positive : 0 < b) :
    goal ≤ a / b ↔ goal * b ≤ a := Nat.le_div_iff_mul_le positive

def persistent (wins total : Nat) : Prop := total + 1 < 2 * wins

theorem survivesOmission (wins total removed : Nat)
    (ok : persistent wins total) (size : wins ≤ total) (one : removed ≤ 1) :
    total - 1 < 2 * (wins - removed) := by
  unfold persistent at ok
  omega

theorem marginal (wins total : Nat) (win : 0 < wins) (size : wins ≤ total)
    (fragile : ¬ persistent wins total) :
    2 * (wins - 1) ≤ total - 1 := by
  unfold persistent at fragile
  omega

end Checks
