import Commit
import Rebase

namespace Repack

open Book

def settle (s : State) (es : List Event) : State × Nat :=
  let (t,rows) := run s es
  if failed ∈ rows then (s,rows.idxOf failed + 1) else (t,0)

theorem firstFalse (xs : List Row) (bad : failed ∈ xs) :
    ∃ pre post, xs = pre ++ failed :: post ∧ failed ∉ pre ∧ xs.idxOf failed = pre.length := by
  induction xs with
  | nil => simp at bad
  | cons x xs ih =>
    by_cases h : x = failed
    · subst x
      exact ⟨[],xs,rfl,by simp,by simp⟩
    · obtain ⟨pre,post,rfl,hp,_⟩ := ih (by simpa [Ne.symm h] using bad)
      have absent : failed ∉ x :: pre := by simp [Ne.symm h,hp]
      refine ⟨x :: pre,post,rfl,absent,?_⟩
      rw [← List.cons_append,List.idxOf_append,ite_eq_right absent,List.idxOf_cons_self,Nat.zero_add]

theorem refused (s : State) (es : List Event) (bad : failed ∈ (run s es).2) :
    ∃ pre post, (run s es).2 = pre ++ failed :: post ∧ failed ∉ pre ∧
      settle s es = (s,pre.length+1) := by
  obtain ⟨pre,post,h,clean,atFault⟩ := firstFalse _ bad
  exact ⟨pre,post,h,clean,by simp [settle,bad,atFault]⟩

theorem conserved (s : State) (es : List Event) (k : Kind)
    (ok : (settle s es).2 = 0) :
    assets (settle s es).1 k = assets s k + incoming k es (run s es).2 := by
  by_cases h : failed ∈ (run s es).2
  · simp [settle,h] at ok
  · simpa [settle,h] using trace_conservation s es k

def choose (head : Reply) (node : Nat) (unit : List Bytes) (n g cost : Nat) :=
  if shorter g cost then repeatTail head node unit n else expanded head node unit n

def deliver (read : Reply → Option (List Event)) (a : Authority) (s : Store)
    (rev : List Event) (r : Reply) : Store × Bool :=
  match read r with
  | none => (s,false)
  | some es => submit a s rev es

variable {read : Reply → Option (List Event)} {a : Authority} {s : Store}
  {rev es : List Event} {head : Reply} {node n : Nat} {unit : List Bytes}

theorem aligned (read : Reply → Option (List Event)) (a : Authority) (s : Store)
    (rev : List Event) (head : Reply) (node : Nat) (unit : List Bytes) (n g cost : Nat) :
    deliver read a s rev (choose head node unit n g cost) =
    deliver read a s rev (expanded head node unit n) :=
  observer (deliver read a s rev) head node unit n g cost

theorem rollback (decoded : read (expanded head node unit n) = some es)
    (bad : failed ∈ (run s.snapshot es).2) (g cost : Nat) :
    deliver read a s rev (choose head node unit n g cost) = (s,false) ∧
    ∃ pre post, (run s.snapshot es).2 = pre ++ failed :: post ∧ failed ∉ pre ∧
      settle s.snapshot es = (s.snapshot,pre.length+1) := by
  rw [aligned,deliver,decoded]
  exact ⟨invalid_batch bad,refused _ _ bad⟩

theorem commitOnce (decoded : read (expanded head node unit n) = some es)
    (g cost : Nat) (ok : (deliver read a s rev (choose head node unit n g cost)).2 = true) :
    let t := (deliver read a s rev (choose head node unit n g cost)).1
    rev = s.log ∧ t.log = s.log ++ es ∧ settle s.snapshot es = (t.snapshot,0) ∧
    (∀ k, assets t.snapshot k = assets s.snapshot k + incoming k es (run s.snapshot es).2) ∧
    (∀ b next, deliver read b t rev next = (t,false)) := by
  rw [aligned,deliver,decoded] at ok ⊢
  change (submit a s rev es).2 = true at ok
  obtain ⟨pin,log,_,post,_,_,_,good⟩ := committed ok
  refine ⟨pin,log,?_,committed_assets ok,?_⟩
  · simp [settle,good,post]
  · intro b next
    unfold deliver
    cases read next with
    | none => rfl
    | some more => exact revision_once ok b more

def prefixEvents (free earned : Nat) : List Event :=
  (if free = 0 then [] else [⟨3,0,0,free⟩]) ++ [⟨2,0,0,earned⟩]

def payments (free earned n : Nat) :=
  prefixEvents free earned ++ Pattern.copies ([⟨7,0,1,21⟩,⟨4,0,0,3⟩] : List Event) n

def view (s : State) : List Nat :=
  [(s.balance 0).free,(s.balance 0).earned,(s.balance 1).free,(s.balance 1).earned,
    s.fees.free,s.fees.earned,s.withdrawn]

def seed : List Nat → State
  | [x,y,u,v,p,q,w] =>
    let base : State := {fees := ⟨p,q⟩,withdrawn := w}
    (base.put 0 ⟨x,y⟩).put 1 ⟨u,v⟩
  | _ => {}

def sample (prior : List Nat) (free earned n : Nat) : Nat × List Nat :=
  let (t,j) := settle (seed prior) (payments free earned n)
  (j,view t)

end Repack

run_cmd Rewards.audit [``Repack.firstFalse,``Repack.refused,``Repack.conserved,
  ``Repack.aligned,``Repack.rollback,``Repack.commitOnce]
