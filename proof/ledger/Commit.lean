import Frame

namespace Book

structure Authority where
  permit : Event → Bool
  stepMax : Nat

structure Store where
  log : List Event
  balance : Nat
  writes : Nat

def Store.snapshot (s : Store) := (run {} s.log).1
def debit (es : List Event) := (es.map Event.n).sum

def ScopeOK (a : Authority) (e : Event) :=
  2 ≤ e.op ∧ e.op ≤ 7 ∧ a.permit e = true ∧ e.n ≤ a.stepMax

def Ready (a : Authority) (s : Store) (rev es : List Event) : Prop :=
  rev = s.log ∧ es ≠ [] ∧ es.length ≤ limit ∧ es.length ≤ s.writes ∧
  debit es ≤ s.balance ∧ (∀ e ∈ es, ScopeOK a e) ∧ failed ∉ (run s.snapshot es).2

instance (a : Authority) (e : Event) : Decidable (ScopeOK a e) := by
  unfold ScopeOK
  infer_instance

instance (a : Authority) (s : Store) (rev es : List Event) : Decidable (Ready a s rev es) := by
  unfold Ready
  infer_instance

def submit (a : Authority) (s : Store) (rev es : List Event) : Store × Bool :=
  if Ready a s rev es then
    (⟨s.log ++ es, s.balance - debit es, s.writes - es.length⟩, true)
  else (s, false)

theorem reject_batch {a : Authority} {s : Store} {rev es : List Event}
    (h : ¬ Ready a s rev es) : submit a s rev es = (s, false) := by
  simp [submit,h]

theorem invalid_batch {a : Authority} {s : Store} {rev es : List Event}
    (h : failed ∈ (run s.snapshot es).2) : submit a s rev es = (s, false) :=
  reject_batch fun ok => ok.2.2.2.2.2.2 h

theorem committed {a : Authority} {s : Store} {rev es : List Event}
    (ok : (submit a s rev es).2 = true) :
    let t := (submit a s rev es).1
    rev = s.log ∧ t.log = s.log ++ es ∧ t.log ≠ rev ∧
    t.snapshot = (run s.snapshot es).1 ∧
    t.balance + debit es = s.balance ∧ t.writes + es.length = s.writes ∧
    (∀ e ∈ es, ScopeOK a e) ∧ failed ∉ (run s.snapshot es).2 := by
  by_cases h : Ready a s rev es
  · rw [submit, ite_eq_left h]
    obtain ⟨r, ne, _, count, budget, allow, success⟩ := h
    refine ⟨r, rfl, ?_, ?_, Nat.sub_add_cancel budget, Nat.sub_add_cancel count, allow, success⟩
    · change s.log ++ es ≠ rev
      rw [r]
      simp [ne]
    · change (run {} (s.log ++ es)).1 = _
      rw [run_append]
      rfl
  · simp [submit,h] at ok

theorem revision_once {a : Authority} {s : Store} {rev es : List Event}
    (ok : (submit a s rev es).2 = true) (other : Authority) (more : List Event) :
    let t := (submit a s rev es).1
    submit other t rev more = (t,false) :=
  reject_batch fun h => (committed ok).2.2.1 h.1.symm

theorem committed_assets {a : Authority} {s : Store} {rev es : List Event}
    (ok : (submit a s rev es).2 = true) (k : Kind) :
    let t := (submit a s rev es).1
    assets t.snapshot k = assets s.snapshot k + incoming k es (run s.snapshot es).2 := by
  dsimp only
  rw [(committed ok).2.2.2.1, trace_conservation]

theorem snapshot_read (s : Store) (w : Nat) (h : w < limit) :
    (step s.snapshot ⟨0,w,0,0⟩).1 = s.snapshot := by rw [read_balance _ h]

end Book
