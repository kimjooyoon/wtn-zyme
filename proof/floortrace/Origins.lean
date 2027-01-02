import Program

namespace FloorTrace.Origins
open FloorTrace.Program

structure Observation where
  r : Request
  token : Option Nat

abbrev Bins := Nat → Nat → Bool

def identity : Bins := fun id seed => decide (seed = id)

def atPoint (b : Bins) (seed old : Nat) : Prop :=
  ∀ id, b id seed = decide (old = id)

def source (t : Table) (r : Request) : Nat :=
  match r.op with
  | .init => 0
  | .read => r.target
  | .advance => expected t r.target

def predicted (t : Table) (b : Bins) (seed : Nat) (r : Request) : Nat :=
  let empty := b 0 seed
  let hit := b (source t r) seed
  match r.op with
  | .init => if hit then 5 else 2
  | .read => if empty then 1 else if hit then 6 else 3
  | .advance => if hit then 7 else if empty then 1 else 4

theorem predicts (t : Table) {b : Bins} {seed old : Nat} (p : atPoint b seed old)
    (bound : old ≤ 64) (r : Request) :
    predicted t b seed r = locked t.link old r := by
  rw [← decode t old r bound]
  unfold atPoint at p
  rcases r with ⟨op, target, lost⟩
  cases op <;> simp [predicted, source, code, p]

def transfer (b : Bins) (src dst : Nat) : Bins := fun id seed =>
  (b id seed && decide (id ≠ src)) || (decide (id = dst) && b src seed)

theorem moves {b : Bins} {seed old : Nat} (p : atPoint b seed old) (src dst : Nat) :
    atPoint (transfer b src dst) seed (if old = src then dst else old) := by
  intro id
  unfold atPoint at p
  simp only [transfer, p]
  by_cases hit : old = src
  · subst src
    by_cases same : old = id
    · subst id
      simp [eq_comm]
    · simp [same, eq_comm]
  · by_cases same : old = id
    · subst id
      simp [hit]
    · simp [hit, same]

def step (t : Table) (b : Bins) (r : Request) : Bins :=
  if r.op = .read then b else transfer b (source t r) r.target

theorem partition (t : Table) {b : Bins} {seed old : Nat} (p : atPoint b seed old)
    (bound : old ≤ 64) (r : Request) :
    atPoint (step t b r) seed (advance old r (locked t.link old r)) := by
  rcases r with ⟨op, target, lost⟩
  cases op with
  | read =>
    rw [unchanged]
    exact p
  | init =>
    have m := moves p 0 target
    simp only [step, source, locked, reduceCtorEq, ite_false]
    split <;> rename_i h <;> simp [h, advance, changes] at m ⊢ <;> exact m
  | advance =>
    have m := moves p (expected t target) target
    rw [← decode t old _ bound]
    simp only [step, source, code, reduceCtorEq, ite_false]
    by_cases hit : old = expected t target
    · simp [hit, advance, changes] at m ⊢
      exact m
    · simp only [hit, ite_false] at m ⊢
      split <;> exact m

def admits (o : Observation) (c : Nat) : Prop :=
  o.token = none ∨ o.token = some c

def consistent : List Observation → List Nat → Prop
  | [], cs => cs = []
  | q :: qs, cs =>
    if q.r.lost then cs = [] else
    match cs with
    | [] => False
    | c :: rest => admits q c ∧ consistent qs rest

def possible (t : Table) (seed : Nat) (z : End) (b : Bins) : List Observation → Prop
  | [] => ∃ k, b k seed = true ∧ z = .known k
  | q :: qs =>
    let c := predicted t b seed q.r
    if q.r.lost then changes c = true ∧ z = .unknown (source t q.r) q.r.target
    else admits q c ∧ possible t seed z (step t b q.r) qs

theorem preimage (t : Table) (old : Nat) (bound : old ≤ 64) (r : Request)
    (ok : changes (locked t.link old r) = true) : source t r = old := by
  rw [← decode t old r bound] at ok
  rcases r with ⟨op, target, lost⟩
  cases op <;> simp only [code, changes] at ok <;>
    split at ok <;> first | contradiction | (split at ok <;> contradiction) | exact Eq.symm (by assumption)

theorem exact_history (t : Table) (seed : Nat) (z : End) (events : List Observation)
    (b : Bins) (old : Nat) (p : atPoint b seed old) (bound : old ≤ 64)
    (targets : ∀ q ∈ events, q.r.target ≤ 64) :
    let actual := serial t.link old (events.map Observation.r)
    possible t seed z b events ↔
      consistent events actual.1 ∧ z = actual.2 ∧ actual.2 ≠ .invalid := by
  induction events generalizing old b with
  | nil =>
    unfold atPoint at p
    simp [possible, consistent, serial, p]
  | cons q qs ih =>
    have tail := ih (step t b q.r) _ (partition t p bound q.r)
      (by unfold advance; split; exact targets q (by simp); exact bound)
      (by intro x hx; exact targets x (by simp [hx]))
    simp only [possible, consistent, predicts t p bound, List.map_cons, serial, emit]
    by_cases lost : q.r.lost = true
    · by_cases ok : changes (locked t.link old q.r) = true
      · simp [lost, ok, preimage t old bound q.r ok]
      · simp [lost, ok]
    · simp only [lost, Bool.false_eq_true, ite_false, tail, and_assoc]

theorem all_starts (t : Table) (seed : Nat) (z : End) (events : List Observation)
    (bound : seed ≤ 64) (targets : ∀ q ∈ events, q.r.target ≤ 64) :
    let actual := serial t.link seed (events.map Observation.r)
    possible t seed z identity events ↔
      consistent events actual.1 ∧ z = actual.2 ∧ actual.2 ≠ .invalid :=
  exact_history t seed z events identity seed (fun _ => rfl) bound targets

end FloorTrace.Origins
