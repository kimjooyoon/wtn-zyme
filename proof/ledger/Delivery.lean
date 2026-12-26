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

def decode (before : List Cell) : List Cell → List (Option Nat)
  | [] => []
  | c :: cells => resolve before c :: decode (before ++ [c]) cells

theorem literals {keys : List Nat} {cells before : List Cell} (ok : checked before keys cells) :
    decode before cells = keys.map some := by
  induction keys generalizing before cells with
  | nil => cases cells <;> simp_all [checked, decode]
  | cons key keys ih =>
    cases cells with
    | nil => contradiction
    | cons c cells =>
      simp only [checked] at ok
      simp [decode, ok.1, ih ok.2]

inductive Pages : List Nat → List (List Cell) → Prop where
  | done : Pages [] []
  | step {keys cells pages} (positive : 0 < cells.length)
      (accepted : checked [] (keys.take cells.length) cells)
      (rest : Pages (keys.drop cells.length) pages) :
      Pages keys (cells :: pages)

theorem advances {keys : List Nat} {cells : List Cell}
    (positive : 0 < cells.length) (ok : checked [] (keys.take cells.length) cells) :
    cells.length ≤ keys.length ∧ (keys.drop cells.length).length < keys.length := by
  have h := aligned ok
  rw [List.length_take] at h
  rw [List.length_drop]
  omega

theorem ordered {keys pages} (ok : Pages keys pages) :
    pages.flatMap (decode []) = keys.map some := by
  induction ok with
  | done => rfl
  | @step keys cells pages _ accepted _ ih =>
    rw [List.flatMap_cons, literals accepted, ih, ← List.map_append, List.take_append_drop]

theorem bounded {keys pages} (ok : Pages keys pages) : pages.length ≤ keys.length := by
  induction ok with
  | done => exact Nat.le_refl 0
  | step pos accepted _ ih =>
    have h := (advances pos accepted).2
    rw [List.length_cons]
    omega

theorem empty_page {keys pages} : ¬ Pages keys ([] :: pages) := by
  intro h
  cases h with
  | step pos _ _ => exact Nat.lt_irrefl 0 pos

theorem no_cross_page {keys pages i cells} : ¬ Pages keys ((.ref i :: cells) :: pages) := by
  intro h
  cases h with
  | step _ accepted _ =>
    cases keys <;> simp [checked, reset] at accepted

def route (first second : Nat) : Nat := if first = 0 ∧ second = 0 then 3 else 1

theorem two_passes {first second} : route first second = 3 ↔ first = 0 ∧ second = 0 := by
  simp [route]

end Delivery
