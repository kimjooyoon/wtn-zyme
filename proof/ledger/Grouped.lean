import Std

namespace Grouped

abbrev limit : Nat := 2 ^ 64
abbrev Pair := Nat × Nat
abbrev Item := Nat × Bool

def fits (s : Pair) : Prop := s.1 < limit ∧ s.2 < limit
instance (s : Pair) : Decidable (fits s) := by unfold fits; infer_instance

def stake (x : Item) : Nat := if x.2 then 0 else x.1

def add (s : Pair) (x : Item) : Pair := (s.1 + x.1, s.2 + stake x)

def step (s : Pair) (x : Item) : Option Pair :=
  if fits (add s x) then some (add s x) else none

def run (s : Pair) : List Item → Option Pair
  | [] => some s
  | x :: xs => (step s x).bind (fun t => run t xs)

def total (s : Pair) (xs : List Item) : Pair :=
  (s.1 + (xs.map Prod.fst).sum, s.2 + (xs.map stake).sum)

theorem step_total (s : Pair) (x : Item) (xs : List Item) :
    total s (x :: xs) = total (add s x) xs := by
  simp [total, add, Nat.add_assoc]

theorem prefix_fits (s : Pair) (xs : List Item) (h : fits (total s xs)) : fits s := by
  simp only [fits, total] at *
  omega

theorem exact_run (s : Pair) (xs : List Item) (h : fits s) :
    run s xs = if fits (total s xs) then some (total s xs) else none := by
  induction xs generalizing s with
  | nil => simp [run, total, h]
  | cons x xs ih =>
    rw [step_total, run]
    unfold step
    by_cases hx : fits (add s x)
    · rw [ite_eq_left hx, Option.bind_some, ih _ hx]
    · have hn : ¬ fits (total (add s x) xs) := fun ht => hx (prefix_fits _ _ ht)
      simp [hx, hn]

theorem split (s : Pair) (xs ys : List Item) :
    run s (xs ++ ys) = (run s xs).bind (fun t => run t ys) := by
  induction xs generalizing s with
  | nil => rfl
  | cons x xs ih =>
    simp only [List.cons_append, run]
    cases step s x with
    | none => rfl
    | some t => exact ih t

theorem no_overdraw (xs : List Item) :
    (total (0,0) xs).2 ≤ (total (0,0) xs).1 := by
  simp only [total, Nat.zero_add]
  induction xs with
  | nil => simp
  | cons x xs ih =>
    have hs : stake x ≤ x.1 := by simp [stake]; split <;> omega
    simp only [List.map_cons, List.sum_cons]
    omega

def spend (s : Pair) (earned has : Nat) : Option (List Nat) :=
  if s.1 + s.2 < limit ∧ earned ≤ has then
    let free := min (has - earned) s.1
    some [s.1, s.2, has, s.1 + s.2 - has, if has ≥ s.1 then 1 else 0,
      if has ≥ s.1 then free else 0, if has ≥ s.1 then s.1 - free else 0]
  else none

theorem quote (xs : List Item) (earned has : Nat) :
    (run (0,0) xs).bind (fun t => spend t earned has) =
      if fits (total (0,0) xs) then spend (total (0,0) xs) earned has else none := by
  rw [exact_run _ _ (by decide)]
  split <;> rfl

theorem reject_prefix (xs ys : List Item) (h : ¬ fits (total (0,0) xs)) :
    run (0,0) (xs ++ ys) = none := by
  rw [split, exact_run _ _ (by decide), ite_eq_right h]
  rfl

end Grouped
