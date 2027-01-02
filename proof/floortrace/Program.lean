import Serial

namespace FloorTrace.Program

structure Table where
  prev : Nat → Nat
  valid : Nat → Nat → Bool

def Table.link (t : Table) (old target : Nat) : Bool :=
  decide (old = t.prev target) && t.valid old target

def expected (t : Table) (target : Nat) :=
  let p := t.prev target
  if p ≠ 0 ∧ t.valid p target = true then p else 65

theorem guard_hit (t : Table) (old target : Nat) (bound : old ≤ 64) :
    old = expected t target ↔ old ≠ 0 ∧ t.link old target = true := by
  simp only [expected, Table.link, Bool.and_eq_true, decide_eq_true_eq]
  split
  · rename_i h
    constructor
    · rintro rfl
      exact ⟨h.1, rfl, h.2⟩
    · exact fun h' => h'.2.1
  · rename_i h
    constructor
    · intro eq
      subst old
      exact False.elim (Nat.not_succ_le_self 64 bound)
    · rintro ⟨nz, rfl, ok⟩
      exact False.elim (h ⟨nz, ok⟩)

def code (t : Table) (old : Nat) (r : Request) : Nat :=
  match r.op with
  | .init => if old = 0 then 5 else 2
  | .read => if old = 0 then 1 else if old = r.target then 6 else 3
  | .advance => if old = expected t r.target then 7 else if old = 0 then 1 else 4

theorem decode (t : Table) (old : Nat) (r : Request) (bound : old ≤ 64) :
    code t old r = locked t.link old r := by
  rcases r with ⟨op, target, lost⟩
  cases op with
  | init | read => rfl
  | advance =>
    simp only [code, locked, guard_hit t old target bound]
    by_cases zero : old = 0 <;> simp [zero]

def prepend (xs : List Nat) (r : Result) : Result := (xs ++ r.1, r.2)

def read (target : Nat) : Request := ⟨.read, target, false⟩

theorem reads (t : Table) (old target n : Nat) (tail : List Request) :
    serial t.link old (List.replicate n (read target) ++ tail) =
    prepend (List.replicate n (code t old (read target))) (serial t.link old tail) := by
  induction n with
  | zero => simp [prepend]
  | succ n ih =>
    simp only [List.replicate_succ, List.cons_append, serial, read, emit, Bool.false_eq_true,
      ite_false, unchanged]
    unfold read at ih
    rw [ih]
    rfl

def linked (t : Table) : Nat → List Nat → Prop
  | _, [] => True
  | old, x :: xs => old ≤ 64 ∧ old = expected t x ∧ linked t x xs

def last : Nat → List Nat → Nat
  | old, [] => old
  | _, x :: xs => last x xs

def write (id : Nat) : Request := ⟨.advance, id, false⟩

theorem writes (t : Table) (old : Nat) (xs : List Nat) (tail : List Request)
    (ok : linked t old xs) :
    serial t.link old (xs.map write ++ tail) =
    prepend (List.replicate xs.length 7) (serial t.link (last old xs) tail) := by
  induction xs generalizing old with
  | nil => simp [prepend, last]
  | cons x xs ih =>
    obtain ⟨bound, eq, more⟩ := ok
    have hit : locked t.link old (write x) = 7 := by
      rw [← decode t old _ bound]
      simp [code, write, eq]
    simp only [List.map_cons, List.cons_append, List.length_cons, List.replicate_succ,
      last, serial, hit]
    have step : advance old (write x) 7 = x := rfl
    rw [step, ih x more]
    rfl

theorem write_span (t : Table) (old : Nat) (r : Request) (xs : List Nat)
    (tail : List Request) (bound : old ≤ 64) (ack : r.lost = false)
    (commit : changes (code t old r) = true) (ok : linked t r.target xs) :
    serial t.link old (r :: (xs.map write ++ tail)) =
    prepend (code t old r :: List.replicate xs.length 7)
      (serial t.link (last r.target xs) tail) := by
  simp only [serial, ← decode t old r bound, emit, ack, Bool.false_eq_true, ite_false,
    advance, commit, ite_true, writes t _ xs tail ok]
  rfl

theorem denied (t : Table) (old : Nat) (r : Request) (tail : List Request)
    (bound : old ≤ 64) (ack : r.lost = false) (stop : changes (code t old r) = false) :
    serial t.link old (r :: tail) =
    prepend [code t old r] (serial t.link old tail) := by
  simp only [serial, ← decode t old r bound, emit, ack, Bool.false_eq_true, ite_false,
    advance, stop]
  rfl

theorem barrier (t : Table) (old : Nat) (r : Request) (tail : List Request)
    (bound : old ≤ 64) (lost : r.lost = true) :
    serial t.link old (r :: tail) =
      if changes (code t old r) then ([], .unknown old r.target) else ([], .invalid) := by
  simp only [serial, ← decode t old r bound, emit, lost, ite_true]

end FloorTrace.Program
