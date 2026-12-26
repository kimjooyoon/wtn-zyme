import Compact
import Commit

namespace Book.Streaming

def replay (s : State) : List Event → State
  | [] => s
  | e :: es => replay (retire (after s e) e.arg) es

theorem replay_aligned {s t : State} (h : Aligned s t) (es : List Event) :
    Aligned (run s es).1 (replay t es) := by
  induction es generalizing s t with
  | nil => exact h
  | cons e es ih =>
    rw [run_cons, replay]
    have next : Aligned (after s e) (after t e) := by
      simp only [after, step, h.accepts]
      split
      · exact h.commit _
      · exact h
    exact ih (next.retire e.arg)

def inspect (s : State) (e : Event) : Row :=
  if e.op ≤ 1 ∧ allowed s e then success s e else failed

def Queries (s : State) (es : List Event) :=
  ∀ e ∈ es, e.op ≤ 1 ∨ allowed s e = false

theorem lookup {s t : State} (h : Aligned s t) (e : Event)
    (q : e.op ≤ 1 ∨ allowed s e = false) :
    step s e = (s, inspect t e) := by
  by_cases ok : allowed s e = true
  · have read : e.op ≤ 1 := q.resolve_right (by simp [ok])
    have unchanged : commit s e = s := by
      have cases : e.op = 0 ∨ e.op = 1 := by omega
      rcases cases with p | p <;> simp [commit, p]
    simp [step, ok, unchanged, inspect, read, ← h.accepts, h.reply]
  · simp [step, ok, inspect, ← h.accepts]

theorem stream {s t : State} (h : Aligned s t) (es : List Event) (q : Queries s es) :
    run s es = (s, es.map (inspect t)) := by
  induction es with
  | nil => rfl
  | cons e es ih =>
    have head := lookup h e (q e (by simp))
    have tail := ih (fun a m => q a (List.mem_cons_of_mem e m))
    simp only [run_cons, after, head, tail, List.map_cons]

theorem snapshot (log es : List Event) (q : Queries (run {} log).1 es) :
    run (run {} log).1 es = ((run {} log).1, es.map (inspect (replay {} log))) :=
  stream (replay_aligned ⟨fun _ => rfl, fun _ => rfl, rfl, rfl⟩ log) es q

def samples (s : State) : List Event → List Row
  | [] => []
  | e :: es =>
    let t := after s e
    (if allowed s e then success t e else failed) :: samples t es

theorem receipts (s : State) (es : List Event) : samples s es = (run s es).2 := by
  induction es generalizing s with
  | nil => rfl
  | cons e es ih =>
    rw [run_cons, samples]
    simp only [ih, after, step]
    split <;> rfl

theorem committed_view {a : Authority} {s : Store} {rev es : List Event}
    (ok : (submit a s rev es).2 = true) (qs : List Event)
    (q : Queries (run s.snapshot es).1 qs) :
    samples s.snapshot es = (run s.snapshot es).2 ∧
    run (run s.snapshot es).1 qs =
      ((run s.snapshot es).1, qs.map (inspect (replay {} (s.log ++ es)))) := by
  have eq : (run s.snapshot es).1 = (run {} (s.log ++ es)).1 := by
    rw [← (committed ok).2.2.2.1, Store.snapshot, (committed ok).2.1]
  rw [eq] at q ⊢
  exact ⟨receipts _ _, snapshot _ _ q⟩

end Book.Streaming
