import Refine

namespace Adaptive.Scan

open Book

variable {D : Type} {mask view : Nat}

theorem hidden (h : 2 ≤ view) (engine : Engine D) (mask : Nat) (sink other : Sink)
    (d : D) (idx : Nat) (last : Row) (stack : List Entry) (xs : List Input) :
    let t := loop engine mask view sink d idx last stack xs
    t.attempts = stack.reverse ∧ t = loop engine mask view other d idx last stack xs := by
  induction xs generalizing d idx last with
  | nil => by_cases zero : idx = 0 <;> simp [loop,zero]
  | cons i xs ih =>
    cases eq : fetch mask idx i with
    | inl f => simp [loop,eq]
    | inr e =>
      simpa only [loop,eq,ite_eq_right (Nat.not_lt.mpr h)] using
        (ih (engine d e).1 (idx+1) (engine d e).2)

theorem accounting (engine : Engine D) (mask view : Nat) (sink : Sink)
    (d : D) (idx : Nat) (last : Row) (stack : List Entry) (xs : List Input)
    {r : Summary} (ok : (loop engine mask view sink d idx last stack xs).verdict = .inr r) :
    let t := loop engine mask view sink d idx last stack xs
    t.pulls = idx + xs.length ∧ r.consumed = t.pulls ∧ r.emitted = r.consumed ∧
      r.user = [] ∧ t.attempts.length = stack.length + if view < 2 then xs.length else 0 := by
  induction xs generalizing d idx last stack with
  | nil =>
    by_cases zero : idx = 0
    · simp [loop,zero] at ok
    · simp [loop,zero] at ok
      subst r
      simp [loop,zero]
  | cons i xs ih =>
    cases eq : fetch mask idx i with
    | inl f => simp [loop,eq] at ok
    | inr e =>
      by_cases shown : view < 2
      · cases attempt : sink ⟨idx,e,(engine d e).2⟩ with
        | some f => simp [loop,eq,shown,attempt] at ok
        | none =>
          simp only [loop,eq,shown,ite_true,attempt] at ok ⊢
          have tail := ih _ _ _ _ ok
          simpa [shown,Nat.add_assoc,Nat.add_comm,Nat.add_left_comm] using tail
      · simp only [loop,eq,shown,ite_false] at ok ⊢
        have tail := ih _ _ _ _ ok
        simpa [shown,Nat.add_assoc,Nat.add_comm,Nat.add_left_comm] using tail

theorem exact_limit (engine : Engine D) (mask view : Nat) (sink : Sink)
    (d : D) (idx : Nat) (last : Row) (stack : List Entry)
    (i : Input) (tail : List Input) (cap : limit ≤ idx) :
    loop engine mask view sink d idx last stack (i :: tail) =
      ⟨idx+1,stack.reverse,.inl (4,idx)⟩ := by simp [loop,fetch,cap]

def padded (e : Event) (n : Nat) (last : Input) :=
  List.replicate n (Sum.inr (Direct.wire e)) ++ [last]

theorem accept {idx : Nat} {e : Event} (pass : gate mask e = true) (below : idx < limit) :
    fetch mask idx (.inr (Direct.wire e)) = .inr e := by
  simp [gate] at pass
  have small : ¬ e.op > 7 := by omega
  have ok : decode (Direct.wire e) = some e := rfl
  simp [fetch,Nat.not_le.mpr below,ok,small,pass.2]

theorem overflow (engine : Engine D) (sink : Sink) {e : Event} (pass : gate mask e = true)
    (silent : 2 ≤ view) (d : D) (idx : Nat) (prev : Row) (n : Nat)
    (full : idx+n = limit) (i : Input) :
    loop engine mask view sink d idx prev [] (padded e n i) =
      ⟨limit+1,[],.inl (4,limit)⟩ := by
  induction n generalizing d idx prev with
  | zero =>
    rw [Nat.add_zero] at full
    subst idx
    exact exact_limit _ _ _ _ _ _ _ _ _ [] (Nat.le_refl _)
  | succ n ih =>
    have accepted := accept pass (idx:=idx) (by omega)
    rw [padded,List.replicate_succ,List.cons_append,loop,accepted]
    simp only [ite_eq_right (Nat.not_lt.mpr silent)]
    exact ih _ _ _ (by omega)

theorem capped {q : Zyme.Packet} (valid : Zyme.check q = some ())
    (hot : Direct.detects q 4 [] mask = true) (silent : 2 ≤ view)
    {e : Event} (pass : gate mask e = true) (fit : e.fits = true)
    {i : Input} (raw : Fits i) (engine : Engine D) (d : D) (sink : Sink) :
    Agreement q engine d mask view sink (padded e limit i) ⟨limit+1,[],.inl (4,limit)⟩ := by
  have safe : ∀ x ∈ padded e limit i, Fits x := by
    intro x hx
    rcases List.mem_append.mp hx with left|right
    · rw [(List.mem_replicate.mp left).2]
      simpa [Fits,Direct.wire,Event.fits] using fit
    · rwa [List.mem_singleton.mp right]
  have sim : Simulates Eq (fun _ => True) engine engine := by
    intro a b j eq _
    rw [eq]
    exact ⟨rfl,rfl⟩
  have spec := compiled (view:=view) (sink:=sink) valid hot sim (fun _ _ => trivial)
    (d:=d) rfl safe 0
  unfold scan at spec
  rw [overflow engine sink pass silent _ _ _ _ (Nat.zero_add _) i] at spec
  exact spec

def rejectAt (n : Nat) (f : Fault) : Sink := fun entry =>
  if entry.index = n then some f else none

theorem sink_effect :
    let xs : List Input := [.inr [2,1,0,10],.inl (88,72)]
    let sink := rejectAt 0 (91,53)
    let a : Entry := ⟨0,⟨2,1,0,10⟩,[1,0,10,0,0,0,0,0,0,0,0]⟩
    scan step 11 255 0 sink {} xs = ⟨1,[a],.inl (91,53)⟩ ∧
    scan step 11 255 2 sink {} xs = ⟨2,[],.inl (88,72)⟩ := by decide +kernel

theorem saturated (engine : Engine D) (sink : Sink) {e : Event} (pass : gate mask e = true)
    (silent : 2 ≤ view) (d : D) (idx : Nat) (prev : Row) (n : Nat)
    (full : idx+n = limit) (P : Nat → D → Row → Prop) (init : P idx d prev)
    (next : ∀ j state last, P j state last →
      P (j+1) (engine state e).1 (engine state e).2) :
    ∃ state last, P limit state last ∧
      loop engine mask view sink d idx prev [] (List.replicate n (.inr (Direct.wire e))) =
      ⟨limit,[],.inr ⟨[],last,limit,limit⟩⟩ := by
  induction n generalizing d idx prev with
  | zero =>
    rw [Nat.add_zero] at full
    subst idx
    exact ⟨d,prev,init,rfl⟩
  | succ n ih =>
    have accepted := accept pass (idx:=idx) (by omega)
    rw [List.replicate_succ,loop,accepted]
    simp only [ite_eq_right (Nat.not_lt.mpr silent)]
    exact ih _ _ _ (by omega) (next _ _ _ init)

def unitEvent : Event := ⟨2,0,0,1⟩

def mode (audit : Bool) : Engine State := if audit then audited else step

def finalRow (audit : Bool) (n : Nat) : Row :=
  if audit then Book.observed n true else [1,0,n,0,0,0,0,0,0,0,0]

def Stock (audit : Bool) (n : Nat) (s : State) (last : Row) :=
  quiet s ∧ s.balance 0 = ⟨0,n⟩ ∧ total s = n ∧ (n = 0 ∨ last = finalRow audit n)

theorem increment (audit : Bool) (n : Nat) (s : State) (last : Row)
    (h : Stock audit n s last) :
    Stock audit (n+1) (mode audit s unitEvent).1 (mode audit s unitEvent).2 := by
  obtain ⟨blank,bal,sum,_⟩ := h
  have valid : allowed s unitEvent = true := rfl
  have credit : Book.credit unitEvent := Or.inl rfl
  have quietNext := quiet_step credit blank
  have gross : total (after s unitEvent) = n+1 := by
    rw [total_step s credit,sum]
    rfl
  have account : (after s unitEvent).balance 0 = ⟨0,n+1⟩ := by
    rw [unitEvent,deposit (w:=0) (a:=0) (n:=1) valid,bal]
  have state : (mode audit s unitEvent).1 = after s unitEvent := by cases audit <;> rfl
  unfold Stock
  rw [state]
  refine ⟨quietNext,account,gross,Or.inr ?_⟩
  cases audit with
  | false =>
    change (step s unitEvent).2 = _
    rw [(accepted valid).2]
    simp only [success,show unitEvent.who = 0 from rfl,account,quietNext.2.1,quietNext.2.2]
    rfl
  | true =>
    change auditRow (after s unitEvent) (allowed s unitEvent) = _
    rw [project_row _ _ quietNext,gross,valid]
    rfl

theorem full {q : Zyme.Packet} (valid : Zyme.check q = some ())
    (hot : Direct.detects q 4 [] mask = true) (silent : 2 ≤ view)
    (pass : gate mask unitEvent = true) (audit : Bool) (sink : Sink) :
    Agreement q (mode audit) {} mask view sink
      (List.replicate limit (.inr (Direct.wire unitEvent)))
      ⟨limit,[],.inr ⟨[],finalRow audit limit,limit,limit⟩⟩ := by
  have safe : ∀ i ∈ List.replicate limit (.inr (Direct.wire unitEvent)), Fits i := by
    intro i hi
    rw [(List.mem_replicate.mp hi).2]
    decide
  have initial : Stock audit 0 {} [] :=
    ⟨⟨rfl,rfl,rfl⟩,rfl,by rw [total,assets_empty,assets_empty],Or.inl rfl⟩
  have sim : Simulates Eq (fun _ => True) (mode audit) (mode audit) := by
    intro a b j eq _
    rw [eq]
    exact ⟨rfl,rfl⟩
  have spec := compiled (view:=view) (sink:=sink) valid hot sim (fun _ _ => trivial)
    (d:={}) rfl safe 0
  obtain ⟨_,_,⟨_,_,_,last⟩,runs⟩ := saturated (mode audit) sink pass silent {} 0 []
    limit (Nat.zero_add _) (Stock audit) initial (increment audit)
  unfold scan at spec
  rw [List.replicate_zero,runs,last.resolve_left (by decide)] at spec
  exact spec

end Adaptive.Scan

open Adaptive

run_cmd Direct.inspectProofs [``Scan.size,``Scan.work,``Scan.shape,``Scan.decoded,
  ``Scan.routed,``Scan.instruction,``Scan.fusion,``Scan.compiled,``Scan.unique,
  ``Scan.credit_scope,``Scan.receipt,``Scan.mixed,``Scan.credits,``Scan.hidden,
  ``Scan.accounting,``Scan.exact_limit,``Scan.accept,``Scan.overflow,``Scan.capped,``Scan.sink_effect,
  ``Scan.saturated,``Scan.increment,``Scan.full]
