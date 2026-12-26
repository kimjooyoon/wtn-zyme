import HoldingsUnique

namespace Holdings

open Book Book.Held

def ascending : List Nat → Bool
  | [] | [_] => true
  | i::j::ids => decide (rank i < rank j) && ascending (j::ids)

theorem pairwise {ids : List Nat} (ok : ascending ids = true) :
    ids.Pairwise (fun i j => rank i < rank j) := by
  induction ids with
  | nil => exact .nil
  | cons i ids ih =>
    cases ids with
    | nil => simp
    | cons j tail =>
      rw [ascending,Bool.and_eq_true,decide_eq_true_eq] at ok
      have rest := ih ok.2
      refine List.pairwise_cons.mpr ⟨?_,rest⟩
      intro k mem
      rcases List.mem_cons.mp mem with rfl|h
      · exact ok.1
      · exact Nat.lt_trans ok.1 ((List.pairwise_cons.mp rest).1 k h)

def reflects (s : State) (ids : List Nat) := ascending ids && ids.isPerm s.claims.keys

theorem sorted_keys {s : State} {ids : List Nat} (ok : reflects s ids = true) :
    s.claims.keys.mergeSort compareId = ids := by
  obtain ⟨order,perm⟩ := Bool.and_eq_true_iff.mp ok
  exact List.Perm.eq_of_pairwise (fun _ _ _ _ x y => False.elim (Nat.lt_asymm x y))
    (sorted_index s) (pairwise order)
    ((List.mergeSort_perm s.claims.keys compareId).trans (List.isPerm_iff.mp perm).symm)

def mutations (w : Walk) (retired : Nat) : List Walk :=
  match w.receipts with
  | r::q::rs =>
    match r.result.1 with
    | x::y::xs =>
      let change (rows : Rows) (next : Option Nat) := {r with result := (rows,next)}
      let alter (items : Rows) := {w with receipts := change items r.result.2 :: q :: rs}
      let switched : Entry := (x.1,⟨x.2.earned,x.2.free⟩)
      let skip := q.cursor + 1
      [{w with receipts := [r]},
       {w with receipts := [change r.result.1 none]},
       {w with receipts := change r.result.1 (some skip) :: {q with cursor := skip} :: rs},
       {w with receipts := r :: {q with cursor := skip} :: rs},
       alter (y::x::xs),alter (x::x::xs),alter (switched::y::xs),
       alter ((retired,x.2)::y::xs),
       {w with receipts := r :: {q with purse.earned := q.purse.earned + 1} :: rs}]
    | _ => []
  | _ => []

end Holdings
