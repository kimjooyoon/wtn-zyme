import Held

namespace Holdings

open Book Book.Held

abbrev Entry := Nat × Coins

def Ordered (xs : Rows) := xs.Pairwise (fun x y => rank x.1 < rank y.1)

def compareId (a b : Nat) := decide (rank a ≤ rank b)

def catalog (s : State) (a : Nat) : Rows :=
  (s.claims.keys.mergeSort compareId).filterMap (item s a)

variable {s t : State} {a id : Nat} {v : Coins} {xs : Rows}

theorem item_id {x : Entry} (h : item s a id = some x) : x.1 = id := by
  dsimp only [item] at h
  split at h
  · cases h
    rfl
  · contradiction

theorem catalog_mem :
    (id,v) ∈ catalog s a ↔ s.claim id = .offered a v := by
  rw [catalog,List.mem_filterMap,← offered]
  constructor
  · rintro ⟨i,_,h⟩
    have : id = i := item_id h
    exact this.symm ▸ h
  · intro h
    refine ⟨id,?_,h⟩
    rw [List.mem_mergeSort,Std.TreeMap.mem_keys]
    apply Classical.byContradiction
    intro absent
    have claim := (offered _ _ _ _).mp h
    rw [State.claim,Std.TreeMap.getD_eq_fallback absent] at claim
    contradiction

theorem sorted_index (s : State) :
    (s.claims.keys.mergeSort compareId).Pairwise (fun i j => rank i < rank j) := by
  have sorted := List.pairwise_mergeSort (le := compareId)
    (by simp only [compareId,decide_eq_true_eq]; exact fun _ _ _ => Nat.le_trans)
    (by intro i j; simp only [compareId,Bool.or_eq_true,decide_eq_true_eq]; exact Nat.le_total _ _)
    s.claims.keys
  have unique := (List.mergeSort_perm s.claims.keys compareId).symm.nodup Std.TreeMap.nodup_keys
  apply (sorted.and (List.nodup_iff_pairwise_ne.mp unique)).imp
  rintro i j ⟨le,ne⟩
  exact Nat.lt_of_le_of_ne (of_decide_eq_true le) (fun h => ne (distinct h))

theorem ordered_catalog (s : State) (a : Nat) : Ordered (catalog s a) := by
  apply (sorted_index s).filterMap (item s a)
  intro i j lt x hx y hy
  simpa only [item_id hx,item_id hy] using lt

theorem unique_ids (sorted : Ordered xs) : (xs.map Prod.fst).Nodup := by
  rw [List.nodup_iff_pairwise_ne,List.pairwise_map]
  exact List.Pairwise.imp (fun {_ _} lt eq => (Nat.ne_of_lt lt) (congrArg rank eq)) sorted

theorem unchanged (h : Aligned s t) (a : Nat) : catalog s a = catalog t a := by
  have unique (z : State) : (catalog z a).Nodup := by
    apply List.nodup_iff_pairwise_ne.mpr
    apply List.Pairwise.imp _ (ordered_catalog z a)
    intro x y lt eq
    subst y
    exact Nat.lt_irrefl _ lt
  apply List.Perm.eq_of_pairwise (fun _ _ _ _ x y => False.elim (Nat.lt_asymm x y))
    (ordered_catalog s a) (ordered_catalog t a)
  apply (List.perm_ext_iff_of_nodup (unique s) (unique t)).mpr
  rintro ⟨i,p⟩
  rw [catalog_mem,catalog_mem,← offered,← offered,indexed h]

end Holdings
