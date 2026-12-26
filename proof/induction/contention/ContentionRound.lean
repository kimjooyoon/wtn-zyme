import ContentionOrder

namespace Contention

open MatchedBridge
open Book (Event)

structure Race where
  prior : List Event
  native : Writer
  projected : Writer
  direct : Reader
  cached : Reader
  disk : List Event

def insertRead (old : View) (r : Reader) (cs : List Call) :=
  if r.snapshot.fields = old.fields then Call.read r :: cs else cs ++ [Call.read r]

theorem inserted (old : View) (r : Reader) (cs : List Call) :
    (Call.read r :: cs).Perm (insertRead old r cs) := by
  unfold insertRead
  split
  · exact .refl _
  · exact List.perm_append_comm (l₁ := [Call.read r]) (l₂ := cs)

theorem inserted_writes (old : View) (r : Reader) (cs : List Call) :
    writes (insertRead old r cs) = writes cs := by
  unfold insertRead
  split
  · rfl
  · rw [writes_append,writes,writes,List.append_nil]

namespace Race

def first (r : Race) :=
  if r.native.request.status.isNone then r.native else r.projected

def last (r : Race) :=
  if r.native.request.status.isNone then r.projected else r.native

def requests (r : Race) : List Call :=
  [.read r.direct,.read r.cached,.write r.native,.write r.projected]

def schedule (r : Race) :=
  let old := r.first.request.old
  insertRead old r.direct (insertRead old r.cached [.write r.first,.write r.last])

def ticks (r : Race) :=
  r.requests.flatMap fun c => [c.span.start,c.span.finish]

def checked (p : Zyme.Packet) (ids : List Nat) (r : Race) :=
  decide (r.ticks.Nodup ∧ (∀ i ∈ r.ticks, 1 ≤ i ∧ i ≤ 8) ∧
    Eligible r.prior r.first.request ∧ Eligible r.prior r.last.request ∧
    r.first.request.events ≠ r.last.request.events ∧
    r.first.request.old.fields ≠ r.first.request.new.fields) &&
  arrange 0 (r.schedule.map Call.span) &&
  serial p ids r.disk r.prior r.schedule

def mutations (r : Race) : List Race :=
  let mix := r.cached.snapshot.fields.take 1 ++ r.direct.snapshot.fields.drop 1
  [{r with native.span := r.projected.span, projected.span := r.native.span},
   {r with direct.span := r.cached.span, cached.span := r.direct.span},
   {r with projected.request.status := none},
   {r with projected.request.status := some (19,1)},
   {r with direct.snapshot.fields := mix},
   {r with disk := r.prior ++ r.projected.request.events}]

end Race

variable {p : Zyme.Packet} {ids : List Nat} {r : Race}

theorem occurrence (r : Race) : r.requests.Perm r.schedule := by
  have order : [Call.write r.native,.write r.projected].Perm [.write r.first,.write r.last] := by
    unfold Race.first Race.last
    split
    · exact .refl _
    · exact .swap _ _ _
  have inside := (List.Perm.cons (.read r.cached) order).trans
    (inserted r.first.request.old r.cached _)
  exact (List.Perm.cons (.read r.direct) inside).trans (inserted _ _ _)

theorem write_order (r : Race) : writes r.schedule = [r.first.request,r.last.request] := by
  rw [Race.schedule,inserted_writes,inserted_writes]
  rfl

structure Verified (p : Zyme.Packet) (ids : List Nat) (r : Race) : Prop where
  timestamps : r.ticks.Nodup ∧ ∀ i ∈ r.ticks, 1 ≤ i ∧ i ≤ 8
  eligible : Eligible r.prior r.first.request ∧ Eligible r.prior r.last.request
  distinct : r.first.request.events ≠ r.last.request.events
  visible : r.first.request.old.fields ≠ r.first.request.new.fields
  sequential : Linearizable p ids r.prior r.requests r.disk
  persisted : r.disk = r.prior ++ r.first.request.events
  receipts : r.first.request.status = none ∧ r.last.request.status = some (19,0)
  read : ∀ reader, Call.read reader ∈ r.requests →
    sample ⟨r.prior,0,0⟩ ids = reader.snapshot ∨ sample ⟨r.disk,0,0⟩ ids = reader.snapshot

theorem verify (cert : Zyme.check p = some ()) (fits : ∀ i ∈ ids, i < Book.limit)
    (pass : r.checked p ids = true) : Verified p ids r := by
  simp only [Race.checked,Bool.and_eq_true,decide_eq_true_eq] at pass
  obtain ⟨⟨⟨unique,bounds,a,b,different,seen⟩,windows⟩,accepted⟩ := pass
  have run := executed cert fits accepted
  obtain ⟨disk,reply⟩ := journal run
  rw [write_order] at disk reply
  have ok : ∀ x ∈ [r.first.request,r.last.request], Eligible r.prior x := by simp [a,b]
  obtain ⟨committed,results⟩ := one_commit ok
  rw [results] at reply
  simp only [List.length_singleton,List.replicate_one,List.map_cons,List.map_nil,
    List.cons.injEq,and_true] at reply
  refine ⟨⟨unique,bounds⟩,⟨a,b⟩,different,seen,
    ⟨r.schedule,occurrence r,feasible.mp windows,run⟩,
    disk.symm.trans committed,⟨reply.1.symm,reply.2.symm⟩,?_⟩
  intro reader present
  exact read_atomic run (write_order r) ((occurrence r).mem_iff.mp present) a b

end Contention
