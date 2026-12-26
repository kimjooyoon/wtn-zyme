import ContentionClock

namespace Contention

open Book (Event)
open MatchedBridge

def result (log : List Event) (a : Attempt) :=
  refusal a.authority (a.store log) (a.rev log) a.events

def Eligible (log : List Event) (a : Attempt) :=
  a.revision = log.length ∧ result log a = none

instance (log : List Event) (a : Attempt) : Decidable (Eligible log a) := by
  unfold Eligible
  infer_instance

def responses (log : List Event) : List Attempt → List (Option Fault)
  | [] => []
  | a::as => result log a :: responses (a.published log).log as

variable {log more : List Event} {a b : Attempt} {as : List Attempt}

theorem wins (ok : Eligible log a) :
    (a.published log).log = log ++ a.events ∧ a.events ≠ [] :=
  ⟨(committed ok.2).log,(no_refusal.mp ok.2).2.2.1⟩

theorem stale_after (ok : Eligible log a) (changed : more ≠ []) :
    result (log ++ more) a = some (19,0) := by
  have admitted := (no_refusal.mp ok.2).2
  obtain ⟨_,ne,_,count,debit,permit,_⟩ := admitted
  apply stale_version (s := a.store (log ++ more)) ne ⟨count,debit,permit⟩
  change (log ++ more).take a.revision ≠ log ++ more
  rw [ok.1,List.take_left]
  simp [changed]

theorem unchanged (ok : Eligible log a) (changed : more ≠ []) :
    a.published (log ++ more) = a.store (log ++ more) :=
  (rollback (stale_after ok changed)).1

theorem later (ok : ∀ a ∈ as, Eligible log a) (changed : more ≠ []) :
    commits (log ++ more) as = log ++ more ∧
    responses (log ++ more) as = List.replicate as.length (some (19,0)) := by
  induction as with
  | nil => exact ⟨rfl,rfl⟩
  | cons a as ih =>
    obtain ⟨current,tail⟩ := List.forall_mem_cons.mp ok
    have same : (a.published (log ++ more)).log = log ++ more :=
      congrArg Book.Store.log (unchanged current changed)
    constructor
    · change commits (a.published (log ++ more)).log as = _
      rw [same]
      exact (ih tail).1
    · rw [responses,same,stale_after current changed,(ih tail).2,List.length_cons,List.replicate_succ]

theorem one_commit (ok : ∀ b ∈ a::as, Eligible log b) :
    commits log (a::as) = log ++ a.events ∧
    responses log (a::as) = none :: List.replicate as.length (some (19,0)) := by
  obtain ⟨current,rest⟩ := List.forall_mem_cons.mp ok
  obtain ⟨first,changed⟩ := wins current
  obtain ⟨stable,denied⟩ := later rest changed
  constructor
  · change commits (a.published log).log as = _
    rw [first,stable]
  · rw [responses,first,current.2,denied]

theorem every_order {pool : List Attempt} (ok : ∀ t ∈ pool, Eligible log t)
    (order : pool.Perm (a::as)) :
    commits log (a::as) = log ++ a.events ∧
    responses log (a::as) = none :: List.replicate as.length (some (19,0)) :=
  one_commit (fun b h => ok b (order.mem_iff.mpr h))

theorem no_merging (left : Eligible log a) (right : Eligible log b) :
    commits log [a,b] ≠ log ++ a.events ++ b.events ∧
    (commits log [a,b] = commits log [b,a] ↔ a.events = b.events) := by
  have ab : ∀ t ∈ [a,b], Eligible log t := by simp [left,right]
  have ba : ∀ t ∈ [b,a], Eligible log t := by simp [left,right]
  rw [(one_commit ab).1,(one_commit ba).1]
  simp [(wins right).2]

theorem overdraft :
    let s : Book.Store := ⟨[⟨2,0,0,5⟩],10,2⟩
    let a : Book.Authority := ⟨fun _ => true,5⟩
    let xs : List Event := [⟨4,0,0,3⟩]
    let ys : List Event := [⟨4,0,0,4⟩]
    refusal a s s.log xs = none ∧ refusal a s s.log ys = none ∧
      refusal a s s.log (xs ++ ys) = some (7,1) ∧
      refusal a (Book.Matched.append a s s.log xs).1 s.log ys = some (19,0) := by
  decide +kernel

end Contention
