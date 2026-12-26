import ReuseIndex

namespace Book.Reuse.Read

abbrev Pair := Nat × Nat

def floor (u : Nat) := min (u+1) 1000000000

def screen (u : Nat) (xs : List Pair) := xs.filter fun p => floor u ≤ p.2

def value (i : Nat) : List Pair → Nat
  | [] => 0
  | p :: ps => if p.1 = i then p.2 else value i ps

def covers (keys xs : List Pair) : Prop :=
  ∀ key ∈ keys, ∃ p ∈ xs, p.1 = key.1

def rows (keys xs : List Pair) :=
  keys.map fun key => Row.mk (value key.1 xs) key.2

theorem missing (i : Nat) (xs : List Pair) (h : ∀ p ∈ xs, p.1 ≠ i) :
    value i xs = 0 := by
  induction xs with
  | nil => rfl
  | cons x xs ih =>
    have one := h x (.head _)
    simp only [value,one,↓reduceIte]
    exact ih fun p hp => h p (.tail _ hp)

theorem filtered (i u : Nat) (xs : List Pair)
    (distinct : xs.Pairwise fun x y => x.1 ≠ y.1) :
    value i (screen u xs) - u = value i xs - u := by
  induction xs with
  | nil => rfl
  | cons x xs ih =>
    obtain ⟨ne,rest⟩ := List.pairwise_cons.mp distinct
    by_cases keep : floor u ≤ x.2
    · have eq : screen u (x::xs) = x :: screen u xs := by simp [screen,keep]
      rw [eq,value,value]
      split
      · rfl
      · exact ih rest
    · have eq : screen u (x::xs) = screen u xs := by simp [screen,keep]
      rw [eq,ih rest,value]
      split
      · next same =>
          subst i
          rw [missing _ _ (fun p hp => Ne.symm (ne p hp))]
          unfold floor at keep
          omega
      · rfl

theorem found (i : Nat) (xs ys : List Pair) (h : ∃ x ∈ xs, x.1 = i) :
    value i (xs ++ ys) = value i xs := by
  induction xs with
  | nil => simp at h
  | cons x xs ih =>
    rw [List.cons_append,value,value]
    split
    · rfl
    · next ne =>
        apply ih
        obtain ⟨y,hy,eq⟩ := h
        exact ⟨y,(List.mem_cons.mp hy).resolve_left (fun he => ne (he ▸ eq)),eq⟩

theorem projected (u : Nat) (keys all part rest : List Pair)
    (distinct : all.Pairwise fun x y => x.1 ≠ y.1)
    (chain : screen u all = part ++ rest)
    (stop : rest = [] ∨ covers keys part) :
    price u (rows keys part) = price u (rows keys all) := by
  simp only [price,rows,List.map_map]
  apply List.map_congr_left
  intro key hk
  simp only [Function.comp_apply]
  rw [← filtered key.1 u all distinct,chain]
  rcases stop with rfl | covered
  · rw [List.append_nil]
  · rw [found _ _ _ (covered key hk)]

theorem selection (u k b : Nat) (keys all part rest : List Pair)
    (distinct : all.Pairwise fun x y => x.1 ≠ y.1)
    (chain : screen u all = part ++ rest)
    (stop : rest = [] ∨ covers keys part) :
    let p := best (price u (rows keys part)) k b
    let v := lookup (index (rows keys all)) u k b
    p = best (price u (rows keys all)) k b ∧
    (v.gain = p.gain ∧ v.size = p.size ∧ v.mask = p.mask) := by
  rw [projected u keys all part rest distinct chain stop]
  exact ⟨rfl,equivalent _ _ _ _⟩

end Book.Reuse.Read
