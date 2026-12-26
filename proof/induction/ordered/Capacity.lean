import Replay

namespace Ordered

theorem block (x : Item) (h : classify x = .inr .before) (n i : Nat) (s : Counts)
    (rest : List Item) :
    run i s (List.replicate n x ++ rest) =
    run (i+n) {s with before := s.before+n} rest := by
  induction n generalizing i s with
  | zero => simp
  | succ n ih =>
    simp only [List.replicate_succ,List.cons_append,run,h,ih,Counts.bump]
    rw [Nat.add_right_comm i 1,Nat.add_right_comm s.before 1]
    simp [Nat.add_assoc]

theorem compressed (rev : Revision) (x : Item) (h : classify x = .inr .before)
    (n : Nat) (tail : List Item) :
    project rev (some (List.replicate n x ++ tail)) =
    if envelope rev (n + tail.length) then run n ⟨n,0,0⟩ tail else .inl (27,1) := by
  simp [project,frame,block x h,Counts.zero]

end Ordered

run_cmd Rewards.audit [``Ordered.block,``Ordered.compressed]
