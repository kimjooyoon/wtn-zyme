import Matched

namespace Book.Held

def rank (id : Nat) : Nat :=
  if id < 10 then id * 80000 + 1 else
  if id < 100 then id * 8000 + 2 else
  if id < 1000 then id * 800 + 3 else
  if id < 10000 then id * 80 + 4 else id * 8 + 5

def key (actor id : Nat) := actor * 2^48 + rank id * 65536 + id

theorem rank_bound {id : Nat} (h : id < limit) : rank id < 2^20 := by
  unfold rank
  unfold limit at h
  repeat' split
  all_goals omega

theorem distinct {i j : Nat} (eq : rank i = rank j) : i = j := by
  unfold rank at eq
  repeat' split at eq
  all_goals omega

theorem packed {a i : Nat} (ha : a < limit) (hi : i < limit) :
    key a i < 2^64 ∧ key a i / 2^48 = a ∧ key a i % 65536 = i := by
  have h := rank_bound hi
  unfold key
  unfold limit at ha hi
  omega

theorem before {a b i j : Nat} (hi : i < limit) (hj : j < limit) :
    key a i < key b j ↔ a < b ∨ (a = b ∧ rank i < rank j) := by
  have x := rank_bound hi
  have y := rank_bound hj
  unfold key
  unfold limit at hi hj
  by_cases h : rank i = rank j
  · have := distinct h
    omega
  · omega

def item (s : State) (a id : Nat) : Option (Nat × Coins) :=
  let c := s.claim id
  if c.phase = 1 ∧ c.payer = some a then some (id, c.reward) else none

theorem offered (s : State) (a i : Nat) (p : Coins) :
    item s a i = some (i,p) ↔ s.claim i = .offered a p := by
  unfold item
  cases h : s.claim i <;> simp [Claim.phase, Claim.payer, Claim.reward]

theorem indexed {s t : State} (align : Aligned s t) (a : Nat) :
    item s a = item t a := by
  funext i
  obtain ⟨phase, rest⟩ := Prod.mk.inj (align.offers i)
  obtain ⟨amount, who⟩ := Prod.mk.inj rest
  simp only [item, phase, amount, who]

abbrev Rows := List (Nat × Coins)
def seek (xs : Rows) (cursor : Nat) : Rows :=
  xs.dropWhile (fun x => decide (rank x.1 < rank cursor))
def page (xs : Rows) := (xs.take 50, ((xs.drop 50).head?).map Prod.fst)

theorem same_page (s : Store) (ids : List Nat) (a cursor : Nat) :
    page (seek (ids.filterMap (item s.snapshot a)) cursor) =
    page (seek (ids.filterMap (item (Matched.projected s) a)) cursor) := by
  rw [indexed (Matched.aligned s)]

theorem resume (xs : Rows) (sorted : xs.Pairwise (fun x y => rank x.1 < rank y.1))
    {cursor : Nat} (next : (page xs).2 = some cursor) :
    seek xs cursor = xs.drop 50 ∧ (page xs).1 ++ seek xs cursor = xs := by
  have back : seek xs cursor = xs.drop 50 := by
    have split := List.take_append_drop 50 xs
    have cross := (List.pairwise_append.mp (split.symm ▸ sorted)).2.2
    unfold seek
    conv => lhs; arg 2; rw [← split]
    unfold page at next
    dsimp only at next
    cases tail : xs.drop 50 with
    | nil => simp [tail] at next
    | cons y ys =>
      simp [tail] at next
      rw [tail] at cross
      rw [List.dropWhile_append_of_pos]
      · simp [next]
      · intro x hx
        exact decide_eq_true (next ▸ cross x hx y (by simp))
  exact ⟨back, by rw [back]; exact List.take_append_drop 50 xs⟩

theorem terminal (xs : Rows) (stop : (page xs).2 = none) : (page xs).1 = xs := by
  have split := List.take_append_drop 50 xs
  unfold page at stop
  cases tail : xs.drop 50 with
  | nil => simpa [page,tail] using split
  | cons => simp [tail] at stop

end Book.Held
