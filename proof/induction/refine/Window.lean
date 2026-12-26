import Verified
import Budget
import Lean.Elab.Command
import Lean.Util.CollectAxioms

namespace Refine

structure Cache (α : Type) where
  serial : Nat
  newest : List α

def lookup (c : Cache α) (id : Nat) :=
  if 0 < id ∧ id ≤ c.serial then c.newest[c.serial-id]? else none

def push (c : Cache α) (entry : α) : Cache α :=
  ⟨c.serial+1,(entry :: c.newest).take 8⟩

def replay (c : Cache α) : List (Option α) → Cache α
  | [] => c
  | none :: rest => replay c rest
  | some x :: rest => replay (push c x) rest

def inserted (operations : List (Option α)) := operations.filterMap id |>.length

theorem current (c : Cache α) (x : α) :
    lookup (push c x) (c.serial+1) = some x := by
  simp [lookup,push]

theorem older {c : Cache α} {id : Nat} (ok : id ≤ c.serial) (x : α) :
    lookup (push c x) id = if c.serial + 1 < id + 8 then lookup c id else none := by
  have index : c.serial + 1 - id = c.serial - id + 1 := by omega
  have test : c.serial - id + 1 < 8 ↔ c.serial + 1 < id + 8 := by omega
  simp only [lookup,push,index,List.getElem?_take,List.getElem?_cons_succ,test,
    ok,Nat.le_succ_of_le ok,and_true]
  split <;> split <;> rfl

theorem serial_after (c : Cache α) (ops : List (Option α)) :
    (replay c ops).serial = c.serial + inserted ops := by
  induction ops generalizing c with
  | nil => rfl
  | cons op rest ih =>
    cases op <;> simp [replay,ih,inserted,push,Nat.add_comm,Nat.add_left_comm]

theorem resident {c : Cache α} {id : Nat} (short : c.newest.length ≤ 8) (ok : id ≤ c.serial) (ops : List (Option α)) :
    lookup (replay c ops) id =
      if c.serial + inserted ops < id + 8 then lookup c id else none := by
  induction ops generalizing c with
  | nil =>
    change lookup c id = if c.serial < id + 8 then lookup c id else none
    split
    · rfl
    · rename_i stale
      unfold lookup
      split
      · have len : c.newest.length ≤ c.serial - id → c.newest[c.serial-id]? = none :=
          fun h => List.getElem?_eq_none h
        apply len
        omega
      · rfl
  | cons op rest ih =>
    cases op with
    | none => exact ih short ok
    | some x =>
      rw [replay,ih (c := push c x) (by simp [push]; omega) (Nat.le_succ_of_le ok),older ok]
      change (if c.serial + 1 + inserted rest < id + 8 then
                if c.serial + 1 < id + 8 then lookup c id else none
              else none) = if c.serial + (inserted rest + 1) < id + 8 then lookup c id else none
      rw [Nat.add_right_comm c.serial 1 (inserted rest),Nat.add_assoc]
      split
      · rw [ite_eq_left (by omega)]
      · rfl

theorem lifetime (c : Cache α) (x : α) (ops : List (Option α)) :
    lookup (replay (push c x) ops) (c.serial + 1) =
      if inserted ops < 8 then some x else none := by
  rw [resident (c := push c x) (id := c.serial + 1) (by simp [push]; omega) (by exact Nat.le_refl _),current]
  change (if c.serial + 1 + inserted ops < c.serial + 1 + 8 then some x else none) = _
  simp only [Nat.add_lt_add_iff_left]

theorem failed (c : Cache α) (n : Nat) :
    replay c (List.replicate n none) = c := by
  induction n with
  | zero => rfl
  | succ n ih => rw [List.replicate_succ,replay,ih]

theorem paging {α : Type} (xs : List α) (start count : Nat) (rest : List (Option β)) (c : Cache β) :
    (xs.drop start).take count ++ xs.drop (start + count) = xs.drop start ∧
    replay c (none :: rest) = replay c rest := ⟨Budget.resume _ _ _,rfl⟩

open Lean

def inspectProofs (names : List Name) : Elab.Command.CommandElabM Unit := do
  for n in names do
    unless (← getEnv).find? n |>.any (·.isTheorem) do throwError "{n}"
    for ax in ← Lean.collectAxioms n do
      unless [``propext,``Classical.choice,``Quot.sound].contains ax do throwError "{n} {ax}"

end Refine
