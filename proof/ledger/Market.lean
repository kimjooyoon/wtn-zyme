import Claims

namespace Market

def credit (u : Nat) (xs : List Nat) := (xs.map (u - ·)).sum

theorem lower {u : Nat} {ys xs : List Nat} (h : ys.Sublist xs) :
    u * ys.length ≤ ys.sum + credit u xs := by
  induction h with
  | slnil => simp [credit]
  | cons x _ ih =>
    simp only [credit, List.map_cons, List.sum_cons] at *
    omega
  | cons_cons x _ ih =>
    simp only [credit, List.map_cons, List.sum_cons, List.length_cons, Nat.mul_succ] at *
    omega

theorem tight {u : Nat} {xs tail : List Nat} (cheap : ∀ x ∈ xs, x ≤ u)
    (expensive : ∀ y ∈ tail, u ≤ y) :
    u * xs.length = xs.sum + credit u (xs ++ tail) := by
  induction xs with
  | nil =>
    simp only [List.length_nil, Nat.mul_zero, List.sum_nil, Nat.zero_add, List.nil_append]
    induction tail with
    | nil => rfl
    | cons x rest ih =>
      have hx := expensive x (by simp)
      have hr := ih (by intros; apply expensive; simp_all)
      simp only [credit,List.map_cons,List.sum_cons] at *
      omega
  | cons x xs ih =>
    have hx := cheap x (by simp)
    have hr := ih (fun y hy => cheap y (List.mem_cons_of_mem _ hy))
    simp only [List.length_cons,Nat.mul_succ,List.sum_cons,List.cons_append,credit,List.map_cons] at *
    omega

theorem optimal {u cap count : Nat} {xs tail ys zs : List Nat}
    (cheap : ∀ x ∈ xs, x ≤ u) (expensive : ∀ x ∈ tail, u ≤ x)
    (stop : xs.length = count ∨ cap < xs.sum + u)
    (sub : zs.Sublist (xs ++ tail)) (perm : ys.Perm zs)
    (budget : ys.sum ≤ cap) (limit : ys.length ≤ count) :
    ys.length ≤ xs.length ∧ (ys.length = xs.length → xs.sum ≤ ys.sum) := by
  have bound := lower (u := u) sub
  rw [← perm.length_eq, ← perm.sum_nat] at bound
  have eq := tight cheap expensive
  constructor
  · by_cases h : xs.length < ys.length
    · have hh := Nat.mul_le_mul_left u h
      rw [Nat.mul_succ] at hh
      omega
    · omega
  · intro h
    rw [h] at bound
    omega

open Claims

theorem reserve_optimal {p : Policy} {before : Store} {actor next u : Nat}
    {xs : List Row} {tail : List Nat}
    (plan : planned p before.ledger actor xs)
    (grant : ∀ x ∈ xs, p.permit x = true)
    (count : xs.length ≤ p.count) (budget : total xs ≤ p.limit)
    (cheap : ∀ x ∈ xs.map Row.bond, x ≤ u) (expensive : ∀ x ∈ tail, u ≤ x)
    (stop : xs.length = p.count ∨ min p.limit (before.ledger.available actor) < total xs + u) :
    (∃ t, direct p before before.rev next actor (some (before.rev,xs)) xs = (⟨next,t⟩,true) ∧
      t.available actor + total xs = before.ledger.available actor ∧
      t.held actor = before.ledger.held actor + total xs) ∧
    ∀ ys zs : List Nat, zs.Sublist (xs.map Row.bond ++ tail) → ys.Perm zs →
      ys.sum ≤ min p.limit (before.ledger.available actor) → ys.length ≤ p.count →
      ys.length ≤ xs.length ∧ (ys.length = xs.length → total xs ≤ ys.sum) := by
  constructor
  · obtain ⟨t,ok,cash,held⟩ := prepared actor plan grant count budget next
    refine ⟨t,?_,cash,held⟩
    rw [direct_eq (fun x hx => (plan.2.2 x hx).1)]
    simpa using ok
  · intro ys zs sub perm hcap hcount
    have h := optimal cheap expensive (by simpa [total] using stop) sub perm hcap hcount
    simpa [total] using h

end Market
