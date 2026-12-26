import EventRows

namespace EventFrame

open Zyme (Packet)
open Book (Event State Row run)
open Book.Streaming (inspect replay)

structure Scope where
  mask : Nat
  actor : Nat × Nat
  claim : Nat × Nat
  recipient : Nat × Nat
  step : Nat

def valid (e : Event) :=
  decide (e.who < Book.limit ∧ e.arg < Book.limit) &&
  match e.op with
  | 0 => decide (e.arg = 0 ∧ e.n = 0)
  | 1 | 6 => decide (e.n = 0)
  | 2 | 3 | 4 => decide (e.arg = 0 ∧ 1 ≤ e.n ∧ e.n ≤ Book.cap)
  | 5 => decide (2 ≤ e.n ∧ e.n ≤ Book.cap)
  | 7 => decide (e.who ≠ e.arg ∧ 2 ≤ e.n ∧ e.n ≤ Book.cap)
  | _ => false

def inside (range : Nat × Nat) (x : Nat) := range.1 ≤ x ∧ x ≤ range.2

instance (range : Nat × Nat) (x : Nat) : Decidable (inside range x) := by
  unfold inside
  infer_instance

def permit (s : Scope) (read : Bool) (e : Event) :=
  decide (s.mask.testBit e.op = true ∧ inside s.actor e.who ∧
    (read = true → e.op ≤ 1) ∧
    (e.op = 1 ∨ e.op = 5 ∨ e.op = 6 → inside s.claim e.arg) ∧
    (e.op = 7 → inside s.recipient e.arg) ∧ e.n ≤ s.step)

def denied (a : Scope) (read : Bool) (e : Event) := valid e && !permit a read e

def authorize (a : Scope) (read : Bool) (es : List Event) := es.findIdx? (denied a read)

def deliver (s : State) (a : Scope) (read : Bool) : Reply → State × (Fault ⊕ List Row)
  | .inl f => (s,.inl f)
  | .inr es =>
    match authorize a read es with
    | some i => (s,.inl (18,i))
    | none => ((run s es).1,.inr (run s es).2)

variable {s : State} {a : Scope} {e : Event} {read : Bool}
  {p : Packet} {b : Blocks} {es qs : List Event} {f : Fault}

theorem admissible_event (ok : Book.allowed s e = true) : valid e = true := by
  simp only [Book.allowed,Bool.and_eq_true,decide_eq_true_eq] at ok
  obtain ⟨⟨who,arg,cap⟩,ok⟩ := ok
  simp only [valid,who,arg,and_self,decide_true,Bool.true_and]
  split at ok <;> simp_all <;> omega

theorem accepted : authorize a read es = none ↔
    ∀ e ∈ es, valid e = true → permit a read e = true := by
  simp [authorize,List.findIdx?_eq_none_iff,denied]

theorem first_denied {i : Nat} (rejected : authorize a read es = some i) :
    ∃ h, valid es[i] = true ∧ permit a read es[i] = false ∧
      ∀ j : Nat, ∀ _ : j < i, valid es[j] = true → permit a read es[j] = true := by
  obtain ⟨hi,bad,pre⟩ := List.findIdx?_eq_some_iff_getElem.mp rejected
  simp only [denied,Bool.and_eq_true,Bool.not_eq_true'] at bad
  refine ⟨hi,bad.1,bad.2,?_⟩
  intro j hj ok
  cases no : permit a read es[j] with
  | true => rfl
  | false => exact False.elim (pre j hj (by simp [denied,ok,no]))

theorem queries (ok : authorize a true qs = none) (s : State) :
    Book.Streaming.Queries s qs := by
  intro x mem
  by_cases good : Book.allowed s x = true
  · have yes := accepted.mp ok x mem (admissible_event good)
    exact .inl ((of_decide_eq_true yes).2.2.1 rfl)
  · exact .inr (Bool.eq_false_iff.mpr good)

theorem atomic (r : Reply) (h : (deliver s a read r).2 = .inl f) :
    deliver s a read r = (s,.inl f) := by
  cases r with
  | inl => cases h; rfl
  | inr events =>
    cases gate : authorize a read events <;> simp [deliver,gate] at h ⊢
    exact h

theorem observation (log : List Event) (ok : authorize a true qs = none) :
    let s := (run {} log).1
    deliver s a true (.inr qs) = (s,.inr (qs.map (inspect (replay {} log)))) := by
  simp only [deliver,ok,Book.Streaming.snapshot log qs (queries ok _)]

theorem compiled_frame (cert : Zyme.check p = some ()) (good : b.full)
    (ok : execute p b = .inr es) (auth : authorize a false es = none) :
    Generated p b.rows es ∧ Book.Certified es (Book.Streaming.samples {} es) ∧
      deliver {} a false (execute p b) =
        ((run {} es).1,.inr (Book.Streaming.samples {} es)) := by
  have program := ready cert good ok
  exact ⟨program,Book.certify _ _ program.frame (Book.Streaming.receipts _ _).symm,
    by simp [deliver,ok,auth,Book.Streaming.receipts]⟩

theorem current (cert : Zyme.check p = some ()) (good : b.full)
    (ok : execute p b = .inr es) (auth : authorize a false es = none)
    (log : List Event) (readable : authorize a true qs = none) :
    let s := (run {} log).1
    let t := (run s es).1
    Generated p b.rows es ∧
    deliver s a false (execute p b) = (t,.inr (Book.Streaming.samples s es)) ∧
    deliver t a true (.inr qs) = (t,.inr (qs.map (inspect (replay {} (log ++ es))))) := by
  have same : (run (run {} log).1 es).1 = (run {} (log ++ es)).1 := by
    rw [Book.run_append]
  exact ⟨ready cert good ok,by simp [deliver,ok,auth,Book.Streaming.receipts],
    by rw [same]; exact observation _ readable⟩

theorem publication {authority : Book.Authority} {store : Book.Store} {rev : List Event}
    (cert : Zyme.check p = some ()) (good : b.full) (ok : execute p b = .inr es)
    (published : (Book.submit authority store rev es).2 = true)
    (readable : authorize a true qs = none) :
    let t := (Book.submit authority store rev es).1
    Generated p b.rows es ∧ t.snapshot = (run store.snapshot es).1 ∧
    t.balance + Book.debit es = store.balance ∧ t.writes + b.rows.length = store.writes ∧
    deliver t.snapshot a true (.inr qs) =
      (t.snapshot,.inr (qs.map (inspect (replay {} (store.log ++ es))))) := by
  have program := ready cert good ok
  obtain ⟨_,log,_,snapshot,balance,count,_⟩ := Book.committed published
  refine ⟨program,snapshot,balance,by rw [← program.count]; exact count,?_⟩
  dsimp only [Book.Store.snapshot]
  rw [log]
  exact observation _ readable

end EventFrame
