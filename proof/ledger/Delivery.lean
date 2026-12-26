import Std

namespace Delivery

inductive Cell where
  | literal (value : Nat)
  | ref (atIndex : Nat)
  | withheld
  | failed
  | encoded

def visible : Cell → Option Nat
  | .literal x => some x
  | _ => none

def resolve (before : List Cell) : Cell → Option Nat
  | .ref i => before[i]?.bind visible
  | c => visible c

theorem reference (before : List Cell) (i x : Nat) :
    resolve before (.ref i) = some x ↔ before[i]? = some (.literal x) := by
  simp only [resolve]
  cases before[i]? with
  | none => simp
  | some c => cases c <;> simp [visible]

theorem earlier {before : List Cell} {i x : Nat} (ok : resolve before (.ref i) = some x) :
    i < before.length := by
  by_cases later : i < before.length
  · exact later
  have h := (reference before i x).mp ok
  rw [List.getElem?_eq_none (Nat.le_of_not_gt later)] at h
  contradiction

theorem reset (i : Nat) : resolve [] (.ref i) = none := by simp [resolve]

theorem withheld {before : List Cell} {i : Nat} (h : before[i]? = some .withheld) :
    resolve before (.ref i) = none := by simp [resolve, h, visible]

theorem indirect {before : List Cell} {i j : Nat} (h : before[i]? = some (.ref j)) :
    resolve before (.ref i) = none := by simp [resolve, h, visible]

def checked (before : List Cell) : List Nat → List Cell → Prop
  | [], [] => True
  | key :: keys, c :: cells => resolve before c = some key ∧ checked (before ++ [c]) keys cells
  | _, _ => False

theorem aligned {keys : List Nat} {cells before : List Cell} (ok : checked before keys cells) :
    keys.length = cells.length := by
  induction keys generalizing before cells with
  | nil => cases cells <;> simp_all [checked]
  | cons key keys ih =>
    cases cells with
    | nil => contradiction
    | cons c cells =>
      simp only [checked] at ok
      exact congrArg Nat.succ (ih ok.2)

theorem distinct {x y : Nat} {rest : List Nat} {cells : List Cell} (ne : x ≠ y) :
    ¬checked [] (x :: y :: rest) (.literal x :: .ref 0 :: cells) := by
  simp [checked, resolve, visible, ne]

theorem gains {base trial : Nat} (positive : base > 0)
    (accept : trial * 100 ≤ base * 97) : trial < base := by omega

theorem overhead {base trial : Nat}
    (accept : trial * 100 ≤ base * 103) : trial ≤ base + (base * 3) / 100 := by omega

end Delivery
