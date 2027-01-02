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

namespace Receipt

inductive Kind where
  | fix | retest | dispute | resolution
deriving DecidableEq

structure Entry (α : Type) where
  kind : Kind
  parent : Option α
  review : Nat

structure Expected where
  kind : Kind
  parent : Nat
  fix : Nat
  review : Nat
deriving DecidableEq

abbrev History := Nat → Option (Entry Nat)

def target (entry : Entry Nat) (prior : Option (Entry Nat)) : Expected :=
  let fix := if entry.kind = .resolution then (prior.bind Entry.parent).getD 0 else 0
  ⟨entry.kind, entry.parent.getD 0, fix, entry.review⟩

def observe (h : History) (key : Nat) (wanted : Expected) : Option Bool :=
  (h key).map fun e => decide (target e (e.parent.bind h) = wanted)

structure Slots where
  id : Slot → Nat
  link : Slot → Entry Slot
  locate : Nat → Option Slot

def expand (s : Slots) (i : Slot) : Entry Nat :=
  let row := s.link i
  ⟨row.kind, row.parent.map s.id, row.review⟩

def indexed (s : Slots) (key : Nat) (wanted : Expected) : Option Bool :=
  (s.locate key).map fun i =>
    decide (target (expand s i) ((s.link i).parent.map (expand s)) = wanted)

structure Represents (h : History) (s : Slots) : Prop where
  lookup : ∀ k, h k = (s.locate k).map (expand s)
  linked : ∀ i j, (s.link i).parent = some j → s.locate (s.id j) = some j

theorem indexed_exact (h : History) (s : Slots) (rep : Represents h s)
    (key : Nat) (wanted : Expected) : indexed s key wanted = observe h key wanted := by
  have parent (i : Slot) :
      (expand s i).parent.bind h = (s.link i).parent.map (expand s) := by
    unfold expand
    cases hp : (s.link i).parent with
    | none => simp [hp]
    | some j => simp [hp, rep.lookup, rep.linked i j hp, expand]
  unfold indexed observe
  rw [rep.lookup]
  cases s.locate key with
  | none => rfl
  | some i => simp [parent]

theorem exact_iff (h : History) (k : Nat) (w : Expected) :
    observe h k w = some true ↔ ∃ e, h k = some e ∧ target e (e.parent.bind h) = w := by
  unfold observe
  cases h k <;> simp

theorem conflict_iff (h : History) (k : Nat) (w : Expected) :
    observe h k w = some false ↔ ∃ e, h k = some e ∧ target e (e.parent.bind h) ≠ w := by
  unfold observe
  cases h k <;> simp

theorem unseen_iff (h : History) (k : Nat) (w : Expected) :
    observe h k w = none ↔ h k = none := by
  unfold observe
  cases h k <;> simp

def extend (h : History) (k : Nat) (e : Entry Nat) : History :=
  fun n => if n = k ∧ h k = none then some e else h n

theorem no_replace (h : History) (k : Nat) (e prior : Entry Nat) (held : h k = some prior) :
    extend h k e = h := by
  funext n
  simp [extend, held]

theorem duplicate (h : History) (k : Nat) (first next : Entry Nat) :
    extend (extend h k first) k next = extend h k first := by
  cases old : h k with
  | none => exact no_replace _ _ _ first (by simp [extend, old])
  | some e => rw [no_replace h k first e old, no_replace h k next e old]

def Retains (h later : History) : Prop :=
  ∀ k e, h k = some e → later k = some e

theorem append_retains (h : History) (k : Nat) (e : Entry Nat) : Retains h (extend h k e) := by
  intro i x hx
  by_cases same : i = k
  · subst i
    rw [no_replace h k e x hx, hx]
  · simp [extend, same, hx]

theorem original_stable (h later : History) (k : Nat) (w : Expected) (e : Entry Nat)
    (kept : Retains h later) (old : h k = some e)
    (bound : ∀ p, e.parent = some p → ∃ prior, h p = some prior) :
    observe later k w = observe h k w := by
  have parent : e.parent.bind later = e.parent.bind h := by
    cases hp : e.parent with
    | none => rfl
    | some p =>
      obtain ⟨prior, hp'⟩ := bound p hp
      exact (kept p prior hp').trans hp'.symm
  simp [observe, old, kept k e old, parent]

theorem wrong_review (h : History) (k : Nat) (w : Expected) (e : Entry Nat)
    (old : h k = some e) (diff : e.review ≠ w.review) : observe h k w = some false := by
  apply (conflict_iff h k w).mpr
  exact ⟨e, old, fun eq => diff (congrArg Expected.review eq)⟩

end Receipt

theorem repeated_read (mark now : Stamp) (fix n : Nat) (xs : List Event) :
    List.replicate n (read mark now (reference fix xs)) =
    (List.replicate n fix).map (fun f => read mark now (fast f xs)) := by
  simp [status_exact]

open Receipt in
theorem observed_window (h : History) (s : Slots) (rep : Represents h s)
    (queries : List (Nat × Expected)) :
    queries.map (fun p => observe h p.1 p.2) =
    queries.map (fun p => indexed s p.1 p.2) := by
  simp only [indexed_exact h s rep]

end Readback
