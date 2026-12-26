import Adaptive
import Compact
import Projection

namespace Adaptive

open Book

variable {D T U I : Type}

def Equivalent (R : D → T → Prop) (left : Result D U) (right : Result T U) :=
  R left.ledger right.ledger ∧ left.control = right.control ∧ left.log = right.log

def Simulates (R : D → T → Prop) (permitted : Event → Prop)
    (base : Engine D) (fast : Engine T) :=
  ∀ d t e, R d t → permitted e →
    R (base d e).1 (fast t e).1 ∧ (base d e).2 = (fast t e).2

theorem simulation {R : D → T → Prop} {permitted : Event → Prop}
    {base : Engine D} {fast : Engine T} (sim : Simulates R permitted base fast)
    (p : Program U I) (d : D) (t : T) (c : Control U) (xs : List I) (related : R d t)
    (scope : ∀ e ∈ events (execute base p d c xs).log, permitted e) :
    Equivalent R (execute base p d c xs) (execute fast p t c xs) := by
  induction xs generalizing d t c with
  | nil => exact ⟨related,rfl,rfl⟩
  | cons i xs ih =>
    cases h : p c.user c.last i with
    | none =>
      simp only [execute,h] at scope ⊢
      exact ih d t c.skip related scope
    | some pair =>
      obtain ⟨e,u⟩ := pair
      simp only [execute,h,events,List.map_cons,List.forall_mem_cons] at scope
      obtain ⟨next,same⟩ := sim d t e related scope.1
      obtain ⟨db,ctrl,log⟩ :=
        ih _ _ (c.receive u (base d e).2) next scope.2
      simp only [execute,h,← same,Equivalent,db,ctrl,log,and_self]

def compact : Engine State := fun s e => (retire (after s e) e.arg,(step s e).2)

theorem compact_sim : Simulates Aligned (fun _ => True) step compact := by
  intro s t e rel _
  have h : Aligned (after s e) (after t e) := by
    simp only [after,step,rel.accepts]
    split
    · exact rel.commit e
    · exact rel
  refine ⟨h.retire e.arg, ?_⟩
  simp only [compact,step,rel.accepts]
  split
  · exact (rel.commit e).reply e
  · rfl

theorem retirement (p : Program U I) (s : State) (c : Control U) (xs : List I) :
    Equivalent Aligned (execute step p s c xs) (execute compact p s c xs) :=
  simulation compact_sim p s s c xs ⟨fun _ => rfl,fun _ => rfl,rfl,rfl⟩ (by simp)

theorem compact_replay (p : Program U I) (s : State) (c : Control U) (xs : List I) :
    let t := execute compact p s c xs
    let z := run s (writes t.log)
    Aligned z.1 t.ledger ∧ z.2 = written t.log := by
  obtain ⟨db,_,log⟩ := retirement p s c xs
  dsimp only
  rw [← log,replay]
  exact ⟨db,rfl⟩

def audited : Engine State := fun s e =>
  (after s e, auditRow (after s e) (allowed s e))

def projected : Engine Nat := fun t e =>
  (Book.advance t e, observed (Book.advance t e) (accepts e))

def Reduced (s : State) (t : Nat) := quiet s ∧ total s = t

theorem credit_sim : Simulates Reduced credit audited projected := by
  intro s t e rel he
  obtain ⟨q,rfl⟩ := rel
  have next := quiet_step he q
  refine ⟨⟨next,total_step s he⟩,?_⟩
  simp only [audited, projected, project_row _ _ next, total_step s he, check_credit s he]

theorem projection (p : Program U I) (c : Control U) (xs : List I)
    (mask : ∀ e ∈ events (execute audited p {} c xs).log, credit e) :
    Equivalent Reduced (execute audited p {} c xs) (execute projected p 0 c xs) := by
  have zero : total {} = 0 := by rw [total, assets_empty, assets_empty]
  exact simulation credit_sim p {} 0 c xs ⟨⟨rfl,rfl,rfl⟩,zero⟩ mask

theorem audit_failure (t : Nat) (c : Control U) (u : U) :
    (c.receive u (observed t false)).user = c.user ∧
    (c.receive u (observed t false)).last = [0,t,t,0,0,0,0,1] := by
  simp [Control.receive, observed]

theorem mask_required :
    let e : Event := ⟨4,0,0,1⟩
    (step {} e).2 = failed ∧ (projected 0 e).2.head? = some 1 := by decide +kernel

end Adaptive
