import Assets
import Transitions

namespace Book

theorem tick_acc (s : State) (es : List Event) (rows : List Row) :
    es.foldl tick (s, rows) =
      ((es.foldl tick (s, [])).1, (es.foldl tick (s, [])).2 ++ rows) := by
  induction es generalizing s rows with
  | nil => rfl
  | cons e es ih =>
    simp only [List.foldl_cons, tick]
    rw [ih _ (_ :: rows), ih _ [_]]
    simp

@[simp] theorem run_nil (s : State) : run s [] = (s, []) := rfl

theorem run_cons (s : State) (e : Event) (es : List Event) :
    run s (e :: es) = ((run (after s e) es).1, (step s e).2 :: (run (after s e) es).2) := by
  simp only [run, List.foldl_cons, tick, after]
  rw [tick_acc _ es [_]]
  simp

theorem run_append (s : State) (xs ys : List Event) :
    run s (xs ++ ys) = ((run (run s xs).1 ys).1, (run s xs).2 ++ (run (run s xs).1 ys).2) := by
  simp only [run, List.foldl_append]
  generalize xs.foldl tick (s, []) = z
  obtain ⟨t, rows⟩ := z
  rw [tick_acc]
  simp

theorem failure_continue {s : State} {e : Event} (h : (step s e).2 = failed) (es : List Event) :
    run s (e :: es) = ((run s es).1, failed :: (run s es).2) := by
  rw [run_cons, h, failure_atomic h]

theorem trace_account (s : State) (es : List Event) (i : Nat)
    (h : ∀ e ∈ es, e.who ≠ i ∧ (e.op = 7 → e.arg ≠ i)) :
    (run s es).1.balance i = s.balance i := by
  induction es generalizing s with
  | nil => rfl
  | cons e es ih =>
    simp only [List.forall_mem_cons] at h
    rw [run_cons]
    exact (ih _ h.2).trans (account_local _ _ h.1.1 h.1.2)

theorem trace_claim (s : State) (es : List Event) (i : Nat)
    (h : ∀ e ∈ es, e.op = 5 ∨ e.op = 6 → e.arg ≠ i) :
    (run s es).1.claim i = s.claim i := by
  induction es generalizing s with
  | nil => rfl
  | cons e es ih =>
    simp only [List.forall_mem_cons] at h
    rw [run_cons]
    exact (ih _ h.2).trans (claim_local _ _ h.1)

theorem row_count (s : State) (es : List Event) : (run s es).2.length = es.length := by
  induction es generalizing s with
  | nil => rfl
  | cons e es ih => simp [run_cons, ih]

def incoming (k : Kind) (es : List Event) (rs : List Row) := (es.zipWith (received k) rs).sum

theorem trace_conservation (s : State) (es : List Event) (k : Kind) :
    assets (run s es).1 k = assets s k + incoming k es (run s es).2 := by
  induction es generalizing s with
  | nil => simp [incoming]
  | cons e es ih =>
    rw [run_cons]
    simp only [ih, conservation, incoming, List.zipWith_cons_cons, List.sum_cons, Nat.add_assoc]

theorem empty_conservation (es : List Event) (k : Kind) :
    assets (run {} es).1 k = incoming k es (run {} es).2 := by
  rw [trace_conservation, assets_empty, Nat.zero_add]

theorem receipts_bound (s : State) (e : Event) (k : Kind) :
    received k e (step s e).2 ≤ cap := by
  simp only [received, failed_iff]
  split
  · omega
  rename_i h
  have ok : allowed s e = true := by simpa using h
  simp [allowed] at ok
  unfold influx
  split
  · exact ok.1.2.2
  · omega

def Bounded (s : State) (budget : Nat) := ∀ k, assets s k ≤ budget

theorem step_bound {s : State} {b : Nat} (h : Bounded s b) (e : Event) :
    Bounded (after s e) (b + cap) := by
  intro k
  rw [conservation]
  exact Nat.add_le_add (h k) (receipts_bound s e k)

theorem run_bound {s : State} {b : Nat} (h : Bounded s b) (es : List Event) :
    Bounded (run s es).1 (b + es.length * cap) := by
  induction es generalizing s b with
  | nil => simpa using h
  | cons e es ih =>
    rw [run_cons, List.length_cons, Nat.succ_mul, ← Nat.add_assoc, Nat.add_right_comm]
    exact ih (step_bound h e)

theorem initial_bound : Bounded {} 0 := fun k => Nat.le_of_eq (assets_empty k)

end Book
