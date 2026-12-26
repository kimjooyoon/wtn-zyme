import Guarded
import Closure

namespace Adaptive

open Book

abbrev Kernel := Zyme.Inputs → Zyme.Result

def job (q : Zyme.Packet) : Kernel := fun ρ => do
  Zyme.evalDag ρ (← Zyme.parseJob q.job)

def ports (u last input : Row) : Zyme.Inputs := fun i =>
  UInt64.ofNat ((input ++ u ++ last)[i.toNat]?.getD 0)

def gate (mask : Nat) (e : Event) := e.op < 8 && mask.testBit e.op

def choose (mask size : Nat) : Zyme.Result → Nat ⊕ Option (Event × Row)
  | none => .inl 7
  | some ((.bit,f) :: values) =>
    if f = 0 then .inr none else
    let cells := values.map (fun x => x.2.toNat)
    match cells.drop size with
    | [op,who,arg,n] =>
      let e : Event := ⟨op,who,arg,n⟩
      if gate mask e then .inr (some (e,cells.take size)) else .inl 26
    | _ => .inl 27
  | _ => .inl 27

def policy (k : Kernel) (mask : Nat) : Policy Row Row :=
  fun u last input => choose mask u.length (k (ports u last input))

theorem job_meaning {q : Zyme.Packet} (h : Zyme.Preserves q) : job q = Zyme.meaning q := by
  obtain ⟨j,_,p,hj,_,hp,_,_,_,_,_,_,h⟩ := h
  funext ρ
  simp only [job,Zyme.meaning,hj,hp]
  exact (h ρ).2

theorem compiled {q : Zyme.Packet} (h : Zyme.check q = some ()) (mask : Nat)
    (engine : Engine D) (s : D) (c : Control Row) (xs : List Row) :
    let f := fun k => drive engine (policy k mask) s c xs
    f (job q) = f (Zyme.invoke q) ∧ f (job q) = f (Zyme.meaning q) := by
  have ok := Zyme.check_sound q h
  rw [job_meaning ok, Zyme.implementation ok]
  exact ⟨rfl,rfl⟩

theorem authorized {mask : Nat} {e : Event} {u : Row} {n : Nat} {out : Zyme.Result}
    (h : choose mask n out = .inr (some (e,u))) : gate mask e = true := by
  unfold choose at h
  split at h <;> try contradiction
  split at h
  · cases h
  dsimp only at h
  split at h <;> try contradiction
  split at h <;> try contradiction
  cases h
  assumption

theorem credit_mask (k : Kernel) {mask : Nat} (hm : mask = 4 ∨ mask = 8 ∨ mask = 12) :
    Restricted (policy k mask) credit := by
  intro u last i e v h
  have ok := authorized h
  simp [gate] at ok
  have valid : ∀ i : Fin 8, mask.testBit i.val = true → i.val = 2 ∨ i.val = 3 := by
    rcases hm with rfl|rfl|rfl <;> decide
  exact valid ⟨e.op,ok.1⟩ ok.2

theorem compiler_replay {q : Zyme.Packet} (h : Zyme.check q = some ())
    {mask : Nat} {s : State} {c : Control Row} {xs : List Row} {result : Result State Row}
    (ok : drive step (policy (Zyme.invoke q) mask) s c xs = .inr result) :
    drive step (policy (job q) mask) s c xs = .inr result ∧
    drive step (policy (Zyme.meaning q) mask) s c xs = .inr result ∧
    run s (writes result.log) = (result.ledger,written result.log) := by
  obtain ⟨a,b⟩ := compiled h mask step s c xs
  exact ⟨a.trans ok, b.symm.trans (a.trans ok), (drive_replay ok).2⟩

end Adaptive

namespace Adaptive

open Book

abbrev Answer := Fault ⊕ (Control Row × List Entry)

def outcome (engine : Engine D) (d : D) (f : Kernel) (mask : Nat)
    (seed : Row) (xs : List Row) : Answer :=
  observe (drive engine (policy f mask) d ⟨seed,[],0⟩ xs)

def Snapshot (q : Zyme.Packet) (mask : Nat) (seed : Row) (xs : List Row) (r : Answer)
    (base fast : Engine State) : Prop :=
  outcome base {} (job q) mask seed xs = r ∧
  outcome base {} (Zyme.invoke q) mask seed xs = r ∧
  outcome fast {} (Zyme.meaning q) mask seed xs = r

theorem receipt_case (q : Zyme.Packet) (mask : Nat) (seed : Row) (xs : List Row)
    (r : Answer) (h : Zyme.check q = some ())
    (sample : outcome step {} (Zyme.meaning q) mask seed xs = r) :
    Snapshot q mask seed xs r step compact := by
  unfold Snapshot
  have cert := Zyme.check_sound q h
  rw [job_meaning cert, Zyme.implementation cert]
  exact ⟨sample,sample,(compact_observed _ _ _ _).symm.trans sample⟩

theorem audit_case (q : Zyme.Packet) (mask : Nat) (seed : Row) (xs : List Row)
    (r : Answer) (h : Zyme.check q = some ()) (hm : mask = 4 ∨ mask = 8 ∨ mask = 12)
    (sample : outcome projected 0 (Zyme.meaning q) mask seed xs = r) :
    Snapshot q mask seed xs r audited audited := by
  unfold Snapshot
  have cert := Zyme.check_sound q h
  rw [job_meaning cert, Zyme.implementation cert]
  have eq : outcome audited {} (Zyme.meaning q) mask seed xs = r :=
    (projection_observed (credit_mask _ hm) _ _).trans sample
  exact ⟨eq,eq,eq⟩

end Adaptive
