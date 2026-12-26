import MatchedRead
import EventAudit

namespace MatchedBridge

open Book

structure Attempt where
  scope : EventFrame.Scope
  funds : Nat
  writes : Nat
  before : Nat
  revision : Nat
  inputs : Lanes.Rows
  events : List Event
  status : Option Fault
  count : Nat
  old : View
  new : View

namespace Attempt

def authority (t : Attempt) : Authority := ⟨EventFrame.permit t.scope false,t.scope.step⟩

def store (t : Attempt) (log : List Event) : Store := ⟨log,t.funds,t.writes⟩

def rev (t : Attempt) (log : List Event) := log.take t.revision

def next (t : Attempt) (log : List Event) :=
  if t.status.isNone then log ++ t.events else log

def published (t : Attempt) (log : List Event) :=
  (Book.Matched.append t.authority (t.store log) (t.rev log) t.events).1

def guarded (t : Attempt) :=
  let range := fun r : Nat × Nat => decide (r.1 ≤ r.2 ∧ r.2 < limit)
  decide (3 < t.scope.mask ∧ t.scope.mask ≤ 511 ∧ 0 < t.writes ∧ t.writes < UInt64.size ∧
    t.funds < UInt64.size ∧ t.scope.step < UInt64.size) &&
  range t.scope.actor && range t.scope.claim && range t.scope.recipient &&
  t.events.all (fun e => EventFrame.valid e && decide (2 ≤ e.op ∧ e.op ≤ 7))

def valid (p : Zyme.Packet) (ids : List Nat) (log : List Event) (t : Attempt) :=
  decide (t.guarded = true ∧ (∀ i ∈ ids, i < limit) ∧ t.before = log.length ∧ t.revision ≤ log.length ∧
    t.count = (t.next log).length ∧
    EventFrame.execute p ⟨[],t.inputs⟩ = .inr t.events ∧
    refusal t.authority (t.store log) (t.rev log) t.events = t.status ∧
    sample (t.store log) ids = t.old ∧ sample (t.store (t.next log)) ids = t.new)

end Attempt

variable {p : Zyme.Packet} {ids : List Nat} {log : List Event} {t : Attempt}

def check (p : Zyme.Packet) (ids : List Nat) (log : List Event) : List Attempt → Bool
  | [] => true
  | t::ts => t.valid p ids log && check p ids (t.next log) ts

def replay (log : List Event) (ts : List Attempt) :=
  ts.foldl (fun prior t => t.next prior) log

def commits (log : List Event) (ts : List Attempt) :=
  ts.foldl (fun prior t => (t.published prior).log) log

structure Corresponds (p : Zyme.Packet) (ids : List Nat) (log : List Event) (t : Attempt) : Prop where
  shape : t.guarded = true
  prior : t.before = log.length
  revision : t.revision ≤ log.length
  generated : EventFrame.Generated p t.inputs t.events
  fault : refusal t.authority (t.store log) (t.rev log) t.events = t.status
  snapshot : Observed (t.store log) ids t.old
  visible : Observed (t.published log) ids t.new
  history : (t.published log).log = t.next log
  length : t.count = (t.published log).log.length
  accepted : t.status = none →
    Committed t.authority (t.store log) (t.rev log) t.events (t.published log)
  aborted : ∀ f, t.status = some f → t.published log = t.store log ∧ t.new = t.old
  restricted : ∀ i, t.status = some (18,i) → Cut t.authority t.funds t.writes t.events i
  invalid : ∀ i, t.status = some (7,i) →
    let receipts := (run (t.store log).snapshot t.events).2
    ∃ h : i < receipts.length, receipts[i] = failed ∧ ∀ j, ∀ _ : j < i, receipts[j] ≠ failed

theorem corresponds (cert : Zyme.check p = some ()) (ok : t.valid p ids log = true) :
    Corresponds p ids log t := by
  simp only [Attempt.valid,decide_eq_true_eq] at ok
  obtain ⟨shape,fits,prior,revision,count,emitted,status,old,new⟩ := ok
  have generated := EventFrame.ready (b := ⟨[],t.inputs⟩) cert (by simp [EventFrame.Blocks.full]) emitted
  have history : (t.published log).log = t.next log := by
    cases h : t.status with
    | none =>
      rw [Attempt.next,h]
      exact (committed (status.trans h)).log
    | some f =>
      rw [Attempt.published,rejected (status.trans h),Attempt.next,h]
      rfl
  have now : sample (t.published log) ids = t.new := by
    change sample (t.store (t.published log).log) ids = _
    rw [history]
    exact new
  refine ⟨shape,prior,revision,generated,status,observed_view fits old,observed_view fits now,history,
    by rw [history]; exact count,fun h => committed (status.trans h),?_,?_,?_⟩
  · intro f bad
    have same : t.published log = t.store log := (rollback (status.trans bad)).1
    rw [same] at now
    exact ⟨same,now.symm.trans old⟩
  · intro i bad
    exact scope_index.mp (status.trans bad)
  · intro i bad
    exact (state_index (status.trans bad)).2.2.2

theorem replay_exact (cert : Zyme.check p = some ()) {ts : List Attempt}
    (ok : check p ids log ts = true) : replay log ts = commits log ts := by
  induction ts generalizing log with
  | nil => rfl
  | cons r rs ih =>
    obtain ⟨one,rest⟩ := Bool.and_eq_true_iff.mp ok
    change replay (r.next log) rs = commits (r.published log).log rs
    rw [(corresponds cert one).history,ih rest]

theorem checked_index (cert : Zyme.check p = some ()) {xs ys : List Attempt}
    (ok : check p ids log (xs ++ t::ys) = true) : Corresponds p ids (commits log xs) t := by
  induction xs generalizing log with
  | nil => exact corresponds cert (Bool.and_eq_true_iff.mp ok).1
  | cons r rs ih =>
    obtain ⟨one,rest⟩ := Bool.and_eq_true_iff.mp ok
    change Corresponds p ids (commits (r.published log).log rs) t
    rw [(corresponds cert one).history]
    exact ih rest

end MatchedBridge
