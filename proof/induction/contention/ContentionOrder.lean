import ContentionWriters

namespace Contention

open Book (Event)
open MatchedBridge

structure Writer where
  span : Window
  request : Attempt

structure Reader where
  span : Window
  snapshot : View

inductive Call where
  | write (w : Writer)
  | read (r : Reader)

def Call.span : Call → Window
  | .write w => w.span
  | .read r => r.span

def writes : List Call → List Attempt
  | [] => []
  | .write w :: cs => w.request :: writes cs
  | .read _ :: cs => writes cs

def serial (p : Zyme.Packet) (ids : List Nat) (disk log : List Event) : List Call → Bool
  | [] => decide (log = disk)
  | .read r :: cs =>
    decide (sample ⟨log,0,0⟩ ids = r.snapshot) && serial p ids disk log cs
  | .write w :: cs =>
    w.request.valid p ids log && serial p ids disk (w.request.next log) cs

inductive Executed (p : Zyme.Packet) (ids : List Nat) :
    List Event → List Call → List Event → Prop where
  | done : Executed p ids log [] log
  | read {r : Reader} (exactView : sample ⟨log,0,0⟩ ids = r.snapshot)
      (matching : Observed ⟨log,0,0⟩ ids r.snapshot)
      (tail : Executed p ids log cs disk) : Executed p ids log (.read r :: cs) disk
  | write {w : Writer} (matching : Corresponds p ids log w.request)
      (tail : Executed p ids (w.request.published log).log cs disk) :
      Executed p ids log (.write w :: cs) disk

variable {p : Zyme.Packet} {ids : List Nat} {disk log : List Event} {cs : List Call}

theorem executed (cert : Zyme.check p = some ()) (fits : ∀ i ∈ ids, i < Book.limit)
    (checked : serial p ids disk log cs = true) : Executed p ids log cs disk := by
  induction cs generalizing log with
  | nil =>
    have same : log = disk := of_decide_eq_true checked
    exact same ▸ Executed.done
  | cons c cs ih =>
    cases c with
    | read r =>
      obtain ⟨h,rest⟩ := Bool.and_eq_true_iff.mp checked
      exact .read (of_decide_eq_true h) (observed_view fits (of_decide_eq_true h)) (ih rest)
    | write w =>
      obtain ⟨h,rest⟩ := Bool.and_eq_true_iff.mp checked
      have good := corresponds cert h
      apply Executed.write good
      rw [good.history]
      exact ih rest

theorem journal (run : Executed p ids log cs disk) :
    commits log (writes cs) = disk ∧
    responses log (writes cs) = (writes cs).map Attempt.status := by
  induction run with
  | done => exact ⟨rfl,rfl⟩
  | read _ _ _ ih => exact ih
  | write h _ ih =>
    refine ⟨ih.1,?_⟩
    rw [writes,responses,List.map_cons,ih.2]
    exact congrArg (fun x => x :: _) h.fault

theorem writes_append (xs ys : List Call) :
    writes (xs ++ ys) = writes xs ++ writes ys := by
  induction xs with
  | nil => rfl
  | cons x xs ih => cases x <;> simp [writes,ih]

theorem read_at {xs ys : List Call} {r : Reader}
    (run : Executed p ids log (xs ++ .read r :: ys) disk) :
    sample ⟨commits log (writes xs),0,0⟩ ids = r.snapshot ∧
    Observed ⟨commits log (writes xs),0,0⟩ ids r.snapshot := by
  induction xs generalizing log with
  | nil =>
    cases run with
    | read eq view _ => exact ⟨eq,view⟩
  | cons x xs ih =>
    rw [List.cons_append] at run
    cases run with
    | read _ _ tail => exact ih tail
    | write _ tail => exact ih tail

theorem read_atomic {a b : Attempt} {r : Reader} (run : Executed p ids log cs disk)
    (two : writes cs = [a,b]) (entered : .read r ∈ cs) (ok : Eligible log a)
    (second : Eligible log b) :
    sample ⟨log,0,0⟩ ids = r.snapshot ∨ sample ⟨disk,0,0⟩ ids = r.snapshot := by
  obtain ⟨xs,ys,rfl⟩ := List.mem_iff_append.mp entered
  have value := (read_at run).1
  have final := (journal run).1
  rw [writes_append,writes] at two final
  cases pre : writes xs with
  | nil =>
    rw [pre] at value
    exact .inl value
  | cons x rest =>
    right
    rw [pre] at value two final
    rw [List.cons_append,List.cons.injEq] at two
    obtain ⟨rfl,tail⟩ := two
    cases rest with
    | nil =>
      rw [List.nil_append] at tail
      rw [List.cons_append,List.nil_append,tail] at final
      rw [← final]
      change sample ⟨(b.published (x.published log).log).log,0,0⟩ ids = _
      rw [(wins ok).1]
      have stable := unchanged second (wins ok).2
      change sample ⟨(x.published log).log,0,0⟩ ids = _ at value
      rw [(wins ok).1] at value
      rw [stable]
      exact value
    | cons y rest =>
      rw [List.cons_append,List.cons.injEq] at tail
      have empty := (List.append_eq_nil_iff.mp tail.2).2
      rw [empty,List.append_nil] at final
      rw [← final]
      exact value

def Linearizable (p : Zyme.Packet) (ids : List Nat) (log : List Event)
    (cs : List Call) (disk : List Event) :=
  ∃ schedule, cs.Perm schedule ∧ Timed 0 (schedule.map Call.span) ∧
    Executed p ids log schedule disk

end Contention
