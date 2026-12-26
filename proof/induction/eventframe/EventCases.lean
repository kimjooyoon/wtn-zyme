import EventCursor

namespace EventFrame

open Lanes (Rows job)
open Zyme (Packet)
open Book (Event State Row run)
open Book.Streaming (samples entries compactEntries replay inspect)

variable {p : Packet} {chunks : List Rows} {reply : Reply} {a : Scope}
  {log es qs writes : List Event} {receipts before after : List Row}

def source (p : Packet) (k : Lanes.Stream) (rs : Rows) : Reply :=
  if rs.length = 0 ∨ Book.limit < rs.length then .inl (4,rs.length)
  else reference p k rs

structure Compared (p : Packet) (chunks : List Rows) (reply : Reply) : Prop where
  check : Zyme.check p = some ()
  streamed : EventFrame.streamed p chunks = reply
  parsed : wire p chunks.flatten = reply
  ordered : source p (job p) chunks.flatten = normalize p reply
  compiled : source p (Zyme.invoke p) chunks.flatten = normalize p reply

theorem compared (ok : Zyme.check p = some ()) (bound : bounded chunks)
    (sample : wire p chunks.flatten = reply) : Compared p chunks reply := by
  refine ⟨ok,(stream_eq bound p).trans sample,sample,?_,?_⟩
  all_goals rw [← sample,wire,source]
  all_goals split
  · rfl
  · exact (equivalence (b := ⟨[],chunks.flatten⟩) ok (by simp [Blocks.full])).1.symm
  · rfl
  · exact (equivalence (b := ⟨[],chunks.flatten⟩) ok (by simp [Blocks.full])).2.symm

theorem admitted (ok : Compared p chunks (.inr es)) :
    Generated p chunks.flatten es := by
  have h := ok.parsed
  unfold wire at h
  split at h
  · contradiction
  · exact ready ok.check (by simp [Blocks.full]) h

def initial (log : List Event) := (run {} log).1
def visible (log qs : List Event) := qs.map (inspect (replay {} log))

structure Replay (log es writes qs : List Event) (before receipts after : List Row) : Prop where
  start : (run (initial log) qs) = (initial log,before)
  projected : entries (initial log) es = writes
  compact : compactEntries (replay {} log) es = writes
  accepted : Book.failed ∉ (run (initial log) writes).2
  processed : run (initial log) es = (initial (log ++ writes),receipts)
  stop : run (initial (log ++ writes)) qs = (initial (log ++ writes),after)

theorem replayed (readable : authorize a true qs = none)
    (pre : visible log qs = before) (kept : entries (initial log) es = writes)
    (all : samples (initial log) es = receipts)
    (post : visible (log ++ writes) qs = after) :
    Replay log es writes qs before receipts after := by
  obtain ⟨identical,valid,_⟩ := Book.Streaming.projection (initial log) es
  rw [kept] at identical valid
  have aligns : Book.Aligned (initial log) (replay {} log) :=
    Book.Streaming.replay_aligned ⟨fun _ => rfl,fun _ => rfl,rfl,rfl⟩ log
  refine ⟨?_,kept,(Book.Streaming.projection_aligned aligns es).symm.trans kept,valid,?_,?_⟩
  · rw [← pre]
    exact Book.Streaming.snapshot log qs (queries readable _)
  · rw [← all,Book.Streaming.receipts]
    apply Prod.ext
    · simp only [initial,Book.run_append] at identical ⊢
      exact identical.symm
    · rfl
  · rw [← post]
    exact Book.Streaming.snapshot (log ++ writes) qs (queries readable _)

theorem projected_commit {store : Book.Store} {authority : Book.Authority} {rev : List Event}
    (sample : Compared p chunks (.inr es))
    (published : (Book.submit authority store rev (entries store.snapshot es)).2 = true) :
    let writes := entries store.snapshot es
    let t := (Book.submit authority store rev writes).1
    Generated p chunks.flatten es ∧ t.snapshot = (run store.snapshot es).1 ∧
    t.balance + Book.debit writes = store.balance ∧ t.writes + writes.length = store.writes ∧
    (run store.snapshot es).2 = Book.compactRun (replay {} store.log) es := by
  obtain ⟨_,eff,balance,count,_,rows⟩ := Book.Streaming.publish published
  exact ⟨admitted sample,eff,balance,count,rows⟩

end EventFrame
