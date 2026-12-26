import PassTrace

namespace PassGraph

open Adaptive Zyme

def stamp (r : Layout) :=
  (((((r.test * 5 + r.d) * 5 + r.c) * 5 + r.b) * 5 + r.a) * 5 + r.k) * 5 + r.arg

def increasing : List Layout → Bool
  | [] | [_] => true
  | x::y::ys => decide (stamp x < stamp y) && increasing (y::ys)

theorem strict {rs : List Layout} (ok : increasing rs = true) :
    rs.Pairwise (fun x y => stamp x < stamp y) := by
  induction rs with
  | nil => exact .nil
  | cons x xs ih =>
    cases xs with
    | nil => simp
    | cons y ys =>
      rw [increasing,Bool.and_eq_true,decide_eq_true_eq] at ok
      have rest := ih ok.2
      refine List.pairwise_cons.mpr ⟨?_,rest⟩
      intro z mem
      rcases List.mem_cons.mp mem with rfl|h
      · exact ok.1
      · exact Nat.lt_trans ok.1 ((List.pairwise_cons.mp rest).1 z h)

theorem different_bytes {cs : List Capture} (ok : cs.all Capture.checked = true)
    (order : increasing (cs.map Capture.layout) = true) :
    (cs.map (fun c => narrow c.layout)).Nodup := by
  have rel := List.pairwise_map.mp (strict order)
  rw [List.nodup_iff_pairwise_ne,List.pairwise_map]
  apply rel.imp_of_mem
  intro x y hx hy lt same
  have eq := congrArg widen same
  rw [(certified (List.all_eq_true.mp ok x hx)).bytes,
      (certified (List.all_eq_true.mp ok y hy)).bytes] at eq
  exact (Nat.ne_of_lt lt) (congrArg stamp eq)

theorem same_output {q h : Packet} (a : check q = some ()) (b : check h = some ())
    (left : Direct.pattern q.code q.roots = true) (right : Direct.pattern h.code h.roots = true)
    (different : q.code ≠ h.code) :
    Zyme.meaning q = Zyme.meaning h ∧ pack q ≠ pack h := by
  rw [Direct.meaning_eq a left,Direct.meaning_eq b right]
  refine ⟨rfl,?_⟩
  obtain ⟨p,picked,_⟩ := round_trip a left
  intro same
  exact different (injective a b picked (same.symm.trans picked)).1

def corrupt (x : Example) :=
  [{x with trace.pulls := x.trace.pulls+1},
   {x with trace.attempts := x.trace.attempts.drop 1},
   {x with trace.verdict := .inl (25,0)},
   {x with trace.verdict := .inl (26,1)}]

end PassGraph
