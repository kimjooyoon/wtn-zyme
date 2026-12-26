import Init

namespace Daemon

def keep (now last : Nat) : Bool := decide (now - last < 3600)

theorem before (last now : Nat) (h : now < last + 3600) : keep now last = true := by
  simp only [keep, decide_eq_true_eq]
  omega

theorem expired (last now : Nat) (h : last + 3600 ≤ now) : keep now last = false := by
  simp only [keep, decide_eq_false_iff_not]
  omega

theorem refresh (old recent now : Nat) (h : old ≤ recent)
    (ok : keep now old) : keep now recent := by
  simp only [keep, decide_eq_true_eq] at *
  omega

structure Entry (Key Code : Type) where
  key : Key
  code : Code
  last : Nat

variable {Key Code : Type}

def Valid (compile : Key → Code) (cache : List (Entry Key Code)) : Prop :=
  ∀ entry ∈ cache, entry.code = compile entry.key

def sweep (now : Nat) (cache : List (Entry Key Code)) := cache.filter (fun e => keep now e.last)

theorem sweep_valid {compile : Key → Code} {cache : List (Entry Key Code)}
    (h : Valid compile cache) (now : Nat) : Valid compile (sweep now cache) := by
  intro e he
  exact h e (List.mem_filter.mp he).1

theorem sweep_live (cache : List (Entry Key Code)) (now : Nat) (e : Entry Key Code) :
    e ∈ sweep now cache ↔ e ∈ cache ∧ now < e.last + 3600 := by
  simp only [sweep, List.mem_filter, keep, decide_eq_true_eq]
  exact and_congr Iff.rfl (by omega)

def reuse [DecidableEq Key] (compile : Key → Code) (key : Key) :
    List (Entry Key Code) → Code
  | [] => compile key
  | e :: xs => if e.key = key then e.code else reuse compile key xs

theorem exact [DecidableEq Key] {compile : Key → Code} {cache : List (Entry Key Code)}
    (h : Valid compile cache) (key : Key) : reuse compile key cache = compile key := by
  induction cache with
  | nil => rfl
  | cons e xs ih =>
    rw [reuse]
    split
    next he => exact (h e (by simp)).trans (congrArg compile he)
    next => exact ih (fun a ha => h a (List.mem_cons_of_mem _ ha))

theorem transparent [DecidableEq Key] {compile : Key → Code} {cache : List (Entry Key Code)}
    (h : Valid compile cache) (key : Key) (now : Nat) {Result : Type} (run : Code → Result) :
    run (reuse compile key (sweep now cache)) = run (compile key) := by
  rw [exact (sweep_valid h now)]

def acquire (owner : Option Nat) (id : Nat) :=
  match owner with
  | some who => (owner, decide (who = id))
  | none => (some id, true)

theorem exclusive (owner : Option Nat) (a b : Nat) (hne : a ≠ b) (win : (acquire owner a).2) :
    (acquire (acquire owner a).1 b).2 = false := by
  cases owner with
  | none => simp [acquire,hne]
  | some who =>
    simp [acquire] at win
    subst who
    simp [acquire,hne]

end Daemon
