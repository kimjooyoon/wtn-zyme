import Init

namespace Readback

abbrev Slot := Fin 64
abbrev Mask := BitVec 64

inductive Event where
  | dispute (fix : Nat) (slot : Slot)
  | resolve (slot : Slot)
  | other
deriving DecidableEq

inductive Status where
  | none | openCase | resolved

def bit (i : Slot) : Mask := (1 : Mask) <<< i.val

def index (f : Nat) : List Event → Mask
  | [] => 0
  | .dispute g i :: tail =>
      if f = g then index f tail ||| bit i else index f tail
  | _ :: tail => index f tail

def closed : List Event → Mask
  | [] => 0
  | .resolve i :: tail => closed tail ||| bit i
  | _ :: tail => closed tail

theorem bit_spec (i j : Slot) : (bit j)[i.val] = true ↔ i = j := by
  simp [bit, Fin.ext_iff]
  omega

theorem index_spec (f : Nat) (i : Slot) (xs : List Event) :
    (index f xs)[i.val] = true ↔ Event.dispute f i ∈ xs := by
  induction xs with
  | nil => simp [index]
  | cons e xs ih =>
    cases e with
    | dispute g j =>
      by_cases h : f = g
      · subst g; simp [index, bit_spec, ih, or_comm]
      · simp [index, h, ih]
    | _ => simp [index, ih]

theorem closed_spec (i : Slot) (xs : List Event) :
    (closed xs)[i.val] = true ↔ Event.resolve i ∈ xs := by
  induction xs with
  | nil => simp [closed]
  | cons e xs ih => cases e <;> simp [closed, bit_spec, ih, or_comm]

theorem set_bit (x : Mask) :
    x ≠ 0 ↔ ∃ i : Slot, x[i.val] = true := by
  constructor
  · intro h
    apply Classical.byContradiction
    intro missing
    apply h
    apply BitVec.eq_of_getElem_eq
    intro i hi
    have h0 : x[i] ≠ true := fun yes => missing ⟨⟨i,hi⟩,yes⟩
    simp [Bool.eq_false_iff.mpr h0]
  · rintro ⟨i,h⟩ rfl
    simp at h

def pending (f : Nat) (xs : List Event) := index f xs &&& ~~~(closed xs)

theorem pending_spec (f : Nat) (xs : List Event) (i : Slot) :
    (pending f xs)[i.val] = true ↔
      Event.dispute f i ∈ xs ∧ Event.resolve i ∉ xs := by
  simp only [pending, BitVec.getElem_and, BitVec.getElem_not, Bool.and_eq_true,
    Bool.not_eq_true', Bool.eq_false_iff, ne_eq, index_spec, closed_spec]

def reference (f : Nat) (xs : List Event) : Status :=
  if ∃ i : Slot, Event.dispute f i ∈ xs then
    if ∃ i : Slot, Event.dispute f i ∈ xs ∧ Event.resolve i ∉ xs then
      .openCase
    else .resolved
  else .none

def fast (f : Nat) (xs : List Event) : Status :=
  if index f xs ≠ 0 then
    if pending f xs ≠ 0 then .openCase else .resolved
  else .none

theorem status_exact (f : Nat) (xs : List Event) : fast f xs = reference f xs := by
  simp only [fast, reference, set_bit, index_spec, pending_spec]

def resolution (f : Nat) (i : Slot) (opened current presented : Nat)
    (xs : List Event) : Bool :=
  decide (current = presented ∧ current % 2 = 1 ∧ opened < current) &&
    (pending f xs)[i.val]

theorem resolution_exact (f : Nat) (i : Slot) (opened current presented : Nat)
    (xs : List Event) :
    resolution f i opened current presented xs = true ↔
      (current = presented ∧ current % 2 = 1 ∧ opened < current) ∧
      Event.dispute f i ∈ xs ∧ Event.resolve i ∉ xs := by
  simp only [resolution, Bool.and_eq_true, decide_eq_true_eq, pending_spec]

theorem no_second_resolution (f : Nat) (i : Slot) (opened current presented : Nat)
    (xs : List Event) :
    resolution f i opened current presented (.resolve i :: xs) ≠ true := by
  simp [resolution_exact]

theorem unresolved_survives (f : Nat) (xs : List Event) (i j : Slot)
    (h : Event.dispute f i ∈ xs) (u : Event.resolve i ∉ xs) (other : i ≠ j) :
    fast f (.resolve j :: xs) = .openCase := by
  rw [status_exact]
  have left : Event.dispute f i ∈ Event.resolve j :: xs := .tail _ h
  have absent : Event.resolve i ∉ Event.resolve j :: xs := by simp [u,other]
  unfold reference
  rw [ite_eq_left ⟨i,left⟩, ite_eq_left ⟨i,left,absent⟩]

structure Stamp where
  links : Nat
  review : Nat
deriving DecidableEq

def read (mark now : Stamp) (state : Status) : Option Status :=
  if mark = now then some state else none

theorem read_unchanged (mark : Stamp) (f : Nat) (xs : List Event) :
    read mark mark (fast f xs) = some (reference f xs) := by
  simp [read, status_exact]

theorem stale (mark now : Stamp) (s : Status)
    (changed : mark.links < now.links ∨ mark.review < now.review) :
    read mark now s = none := by
  have ne : mark ≠ now := by
    intro h
    subst now
    simp at changed
  simp [read, ne]

end Readback
