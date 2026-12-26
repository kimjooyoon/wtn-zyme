import Held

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

end Book.CommitView
