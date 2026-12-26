import Std

namespace Transfer

structure Terms where
  claim : Nat
  phase : Nat
  payer : Nat
  recipient : Nat
  amount : Nat

def bit (a b weight : Nat) := if a = b then 0 else weight

def mask (a b : Terms) :=
  bit a.claim b.claim 1 + bit a.phase b.phase 2 + bit a.payer b.payer 4 +
  bit a.recipient b.recipient 8 + bit a.amount b.amount 16

theorem exact_terms (a b : Terms) : mask a b = 0 ↔ a = b := by
  cases a
  cases b
  simp [mask, bit, Nat.add_eq_zero_iff, and_assoc]

def compareRow : Bool → Option Terms → Option Terms → Option Nat
  | true, some a, some b => some (mask a b)
  | _, _, _ => none

theorem matched (bound : Bool) (expected actual : Option Terms) :
    compareRow bound expected actual = some 0 ↔
      bound = true ∧ ∃ t, expected = some t ∧ actual = some t := by
  cases bound <;> cases expected <;> cases actual <;>
    simp [compareRow, exact_terms]
  exact eq_comm

theorem unresolved (bound : Bool) (expected actual : Option Terms) :
    compareRow bound expected actual = none ↔
      bound = false ∨ expected = none ∨ actual = none := by
  cases bound <;> cases expected <;> cases actual <;> simp [compareRow]

def scan (bound : Bool) (saved rows : List (Option Terms)) :=
  if saved.length = rows.length then List.zipWith (compareRow bound) saved rows
  else List.replicate saved.length (none : Option Nat)

theorem incomplete (bound : Bool) (saved rows : List (Option Terms)) (h : saved.length ≠ rows.length) :
    scan bound saved rows = List.replicate saved.length none := by
  simp [scan, h]

theorem aligned (bound : Bool) (saved rows : List (Option Terms)) (h : saved.length = rows.length)
    (a b : Option Terms) :
    scan bound (a :: saved) (b :: rows) = compareRow bound a b :: scan bound saved rows := by
  simp [scan, h]

end Transfer
