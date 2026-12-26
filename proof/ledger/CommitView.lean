import Held
import Index

namespace Book.CommitView
open Matched Held

abbrev Query := Nat × Nat

def answer (s : State) (claims : List Nat) (q : Query) :=
  (fields (s.balance q.1), page (seek (claims.filterMap (item s q.1)) q.2))

def allowedReads (permit : Nat → Bool) (qs : List Query) :=
  !qs.isEmpty && decide (qs.length ≤ limit) && qs.all (fun q => permit q.1)

def view (compact : Bool) (s : Store) (claims : List Nat) (qs : List Query) :=
  qs.map (answer (if compact then projected s else s.snapshot) claims)

theorem same (compact : Bool) (s : Store) (claims : List Nat) (qs : List Query) :
    view compact s claims qs = view false s claims qs := by
  cases compact
  · rfl
  simp only [view, Bool.false_eq_true, ↓reduceIte]
  apply List.map_congr_left
  intro q _
  unfold answer
  rw [(aligned s).balances, same_page s]

def execute (compact : Bool) (permit : Nat → Bool) (a : Authority) (s : Store)
    (rev es : List Event) (claims : List Nat) (qs : List Query) :=
  if allowedReads permit qs then
    let t := append a s rev es
    if t.2 then (t.1, some (view compact t.1 claims qs)) else (s, none)
  else (s, none)

variable {compact : Bool} {permit : Nat → Bool} {a : Authority} {s : Store}
  {rev es : List Event} {claims : List Nat} {qs : List Query}

theorem denied (q : Query) (mem : q ∈ qs) (no : permit q.1 = false) :
    execute compact permit a s rev es claims qs = (s, none) := by
  have deny : qs.all (fun p => permit p.1) = false := by
    apply Bool.eq_false_iff.mpr
    intro h
    have := List.all_eq_true.mp h q mem
    simp [no] at this
  simp [execute,allowedReads,deny]

theorem atomic_reject (bad : ¬ Ready a s rev es ∨ limit < s.log.length + es.length) :
    execute compact permit a s rev es claims qs = (s, none) := by
  have stop : append a s rev es = (s, false) := by
    by_cases fit : s.log.length + es.length ≤ limit
    · rw [equivalent fit]
      exact reject_batch (bad.resolve_right (Nat.not_lt.mpr fit))
    · simp [append,fit]
  simp [execute,stop]

theorem exact_commit (readable : allowedReads permit qs = true)
    (fit : s.log.length + es.length ≤ limit) (ok : Ready a s rev es) :
    let t := (submit a s rev es).1
    execute compact permit a s rev es claims qs =
    (t, some (qs.map (answer (run s.snapshot es).1 claims))) := by
  have pass : (submit a s rev es).2 = true := by simp [submit,ok]
  have state := (committed pass).2.2.2.1
  simp only [execute,readable,↓reduceIte,equivalent fit,pass]
  rw [same]
  simp [view,state]

theorem stale (pass : (append a s rev es).2 = true) (other : Authority) (next : List Event) :
    let t := (append a s rev es).1
    execute compact permit other t rev next claims qs = (t,none) := by
  have stop := (Matched.once pass other next).2.2.2
  simp [execute,stop]

structure Buffer where
  size : Nat
  actors : Book.Index.Pattern
  cursor : Nat → Nat

def Buffer.push (b : Buffer) (q : Query) : Buffer :=
  ⟨b.size + 1, b.actors.seal b.size q.1, fun i => if i = b.size then q.2 else b.cursor i⟩

def Buffer.get (b : Buffer) (i : Nat) : Query := (b.actors.read i, b.cursor i)

def Buffer.read (b : Buffer) : List Query := (List.range b.size).map b.get

theorem pushed (b : Buffer) (q : Query) :
    (b.push q).read = b.read ++ [q] := by
  have old : (List.range b.size).map (b.push q).get = b.read := by
    apply List.map_congr_left
    intro i hi
    have lt := List.mem_range.mp hi
    simp only [Buffer.get, Buffer.push, Book.Index.sealed_word _ _ (Nat.le_of_lt lt), ite_eq_right (Nat.ne_of_lt lt)]
  have last : (b.push q).get b.size = q := by
    simp [Buffer.get, Buffer.push, Book.Index.sealed_word _ _ (Nat.le_refl _)]
  change (List.range (b.size + 1)).map (b.push q).get = _
  rw [List.range_succ, List.map_append, old, List.map_singleton, last]

theorem restored (b : Buffer) (input : List Query) :
    (input.foldl Buffer.push b).read = b.read ++ input := by
  induction input generalizing b with
  | nil => simp
  | cons q qs ih => simp [ih, pushed]

def empty : Buffer := ⟨0, ⟨0, fun _ => 0⟩, fun _ => 0⟩

theorem replay_exact :
    execute compact permit a s rev es claims (qs.foldl Buffer.push empty).read =
      execute compact permit a s rev es claims qs := by
  rw [restored, show empty.read = [] from rfl, List.nil_append]

def expand {α : Type} (pattern : List α) (n : Nat) :=
  (List.replicate (n / pattern.length) pattern).flatten ++ pattern.take (n % pattern.length)

theorem expanded_size {α : Type} {pattern : List α} (h : 0 < pattern.length) (n : Nat) :
    (expand pattern n).length = n := by
  rw [expand, List.length_append, List.length_take, Nat.min_eq_left (Nat.le_of_lt (Nat.mod_lt n h))]
  have copies (m : Nat) : (List.replicate m pattern).flatten.length = pattern.length * m := by
    induction m with
    | zero => simp
    | succ k ih => simp [List.replicate_succ, ih, Nat.mul_succ, Nat.add_comm]
  rw [copies, Nat.add_comm, Nat.mod_add_div]

theorem streamed {α β : Type} (pattern : List α) (n : Nat) (encode : α → List β) :
    (expand pattern n).flatMap encode =
      (List.replicate (n / pattern.length) (pattern.flatMap encode)).flatten ++
        (pattern.take (n % pattern.length)).flatMap encode := by
  rw [expand, List.flatMap_append]
  congr 1
  generalize n / pattern.length = m
  induction m with
  | zero => simp
  | succ m ih => simp [List.replicate_succ, ih]

end Book.CommitView
