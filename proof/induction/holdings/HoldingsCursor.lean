import HoldingsIndex

namespace Holdings

open Book Book.Held

variable {xs : Rows} {i j : Nat} {row : Entry}

theorem ordered_tail (sorted : Ordered xs) (i : Nat) : Ordered (seek xs i) :=
  List.Pairwise.sublist (List.dropWhile_sublist _) sorted

theorem lower (sorted : Ordered xs) :
    row ∈ seek xs i ↔ row ∈ xs ∧ rank i ≤ rank row.1 := by
  induction xs with
  | nil => simp [seek]
  | cons x xs ih =>
    obtain ⟨head,tail⟩ := List.pairwise_cons.mp sorted
    by_cases h : rank x.1 < rank i
    · have eq : seek (x::xs) i = seek xs i := by simp [seek,h]
      rw [eq,ih tail,List.mem_cons]
      exact ⟨fun ⟨mem,le⟩ => ⟨.inr mem,le⟩,fun ⟨mem,le⟩ =>
        ⟨mem.resolve_left (fun same => (Nat.not_le.mpr h) (same ▸ le)),le⟩⟩
    · have eq : seek (x::xs) i = x::xs := by simp [seek,h]
      rw [eq]
      refine ⟨fun mem => ⟨mem,?_⟩,And.left⟩
      rcases List.mem_cons.mp mem with eq|present
      · exact eq.symm ▸ Nat.le_of_not_lt h
      · exact Nat.le_trans (Nat.le_of_not_lt h) (Nat.le_of_lt (head _ present))

theorem nested (xs : Rows) (forward : rank i ≤ rank j) :
    seek (seek xs i) j = seek xs j := by
  induction xs with
  | nil => rfl
  | cons x xs ih =>
    by_cases h : rank x.1 < rank i
    · simpa [seek,List.dropWhile_cons,h,Nat.lt_of_lt_of_le h forward] using ih
    · simp [seek,List.dropWhile_cons,h]

theorem first_unseen (sorted : Ordered xs) (link : (page (seek xs i)).2 = some j) :
    rank i < rank j ∧ 50 < (seek xs i).length ∧
    seek xs j = (seek xs i).drop 50 ∧ (page (seek xs i)).1 ++ seek xs j = seek xs i := by
  have order := ordered_tail sorted i
  have step := resume _ order link
  obtain ⟨y,atHead,eq⟩ := Option.map_eq_some_iff.mp link
  obtain ⟨ys,suffix⟩ := List.head?_eq_some_iff.mp atHead
  have left : 50 < (seek xs i).length := by
    have size := congrArg List.length suffix
    rw [List.length_drop,List.length_cons] at size
    omega
  have advance : rank i < rank j := by
    have all : ∀ z ∈ seek xs i, rank i ≤ rank z.1 := fun _ h => ((lower sorted).mp h).2
    change List.Pairwise _ _ at order
    cases tail : seek xs i with
    | nil => simp [tail] at left
    | cons x more =>
      rw [tail] at all order suffix
      have inside : y ∈ more := List.mem_of_mem_drop (i := 49) (by
        rw [List.drop_succ_cons] at suffix
        rw [suffix]
        exact List.mem_cons_self)
      rw [← eq]
      exact Nat.lt_of_le_of_lt (all x List.mem_cons_self) ((List.pairwise_cons.mp order).1 _ inside)
  rw [nested _ (Nat.le_of_lt advance)] at step
  exact ⟨advance,left,step⟩

end Holdings
